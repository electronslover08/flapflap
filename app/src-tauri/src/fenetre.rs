//! Fenêtre et système : couleur d'accent de Windows (et son changement pendant
//! que l'application tourne), couleurs de la barre de titre.
//!
//! Accent : `UISettings::GetColorValue` (WinRT, crate `windows` 0.62, déjà
//! compilé par Tauri). Comme WinUI, l'accent du mode clair est `AccentDark1`
//! et celui du mode sombre `AccentLight2` (avec l'accent bleu par défaut de
//! Windows : #005FB8 et #60CDFF, les valeurs de l'application). Un changement
//! d'accent ou de couleurs Windows déclenche `ColorValuesChanged` : l'événement
//! `accent` est envoyé à l'interface, qui recalcule ses couleurs.
//!
//! Barre de titre : `DwmSetWindowAttribute` avec `DWMWA_CAPTION_COLOR` (35),
//! `DWMWA_TEXT_COLOR` (36), `DWMWA_BORDER_COLOR` (34), pris en charge à partir
//! de Windows 11 build 22000 (documentation Microsoft). Sous Windows 10 l'appel
//! échoue : la barre reste celle du thème clair/sombre (`set_theme`), sans
//! erreur visible. `DWMWA_COLOR_DEFAULT` rend la barre du système.

use flapflap_core::apparence::rvb;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, WebviewWindow};

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct AccentSysteme {
    /// Couleur d'accent choisie dans Windows.
    pub accent: String,
    /// Variante pour le mode clair (AccentDark1).
    pub clair: String,
    /// Variante pour le mode sombre (AccentLight2).
    pub sombre: String,
}

/// Couleurs de la barre de titre (« #RRGGBB ») ; absentes : celles du système.
#[derive(Clone, Debug, Deserialize)]
pub struct BarreTitre {
    pub fond: String,
    pub texte: String,
    pub bordure: String,
}

#[cfg(windows)]
pub fn accent_systeme() -> Option<AccentSysteme> {
    use windows::UI::ViewManagement::{UIColorType, UISettings};
    let s = UISettings::new().ok()?;
    let hex = |t: UIColorType| s.GetColorValue(t).ok().map(|c| format!("#{:02x}{:02x}{:02x}", c.R, c.G, c.B));
    Some(AccentSysteme { accent: hex(UIColorType::Accent)?, clair: hex(UIColorType::AccentDark1)?, sombre: hex(UIColorType::AccentLight2)? })
}

#[cfg(not(windows))]
pub fn accent_systeme() -> Option<AccentSysteme> {
    None
}

/// Surveille les couleurs de Windows : événement `accent` à chaque changement.
/// L'abonnement vit autant que l'application (objet gardé dans un statique).
#[cfg(windows)]
pub fn surveiller_accent(app: AppHandle) {
    use std::sync::OnceLock;
    use tauri::Emitter;
    use windows::core::{IInspectable, Ref};
    use windows::Foundation::TypedEventHandler;
    use windows::UI::ViewManagement::UISettings;
    static ABONNEMENT: OnceLock<(UISettings, i64)> = OnceLock::new();
    let Ok(s) = UISettings::new() else { return };
    let gestionnaire = TypedEventHandler::<UISettings, IInspectable>::new(move |_: Ref<UISettings>, _: Ref<IInspectable>| {
        let _ = app.emit("accent", accent_systeme());
        Ok(())
    });
    if let Ok(jeton) = s.ColorValuesChanged(&gestionnaire) {
        let _ = ABONNEMENT.set((s, jeton));
    }
}

#[cfg(not(windows))]
pub fn surveiller_accent(_app: AppHandle) {}

/// Applique les couleurs de la barre de titre ; renvoie false si Windows ne
/// les prend pas en charge (Windows 10) : rien d'autre n'est changé.
#[cfg(windows)]
pub fn barre_titre(window: &WebviewWindow, couleurs: Option<&BarreTitre>) -> bool {
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR};
    const DWMWA_COLOR_DEFAULT: u32 = 0xFFFF_FFFF;
    let Ok(hwnd) = window.hwnd() else { return false };
    let colorref = |hex: &str| {
        let (r, g, b) = rvb(hex);
        (u32::from(b) << 16) | (u32::from(g) << 8) | u32::from(r)
    };
    let (fond, texte, bordure) = match couleurs {
        Some(c) => (colorref(&c.fond), colorref(&c.texte), colorref(&c.bordure)),
        None => (DWMWA_COLOR_DEFAULT, DWMWA_COLOR_DEFAULT, DWMWA_COLOR_DEFAULT),
    };
    let mut ok = true;
    for (attribut, valeur) in [(DWMWA_CAPTION_COLOR, fond), (DWMWA_TEXT_COLOR, texte), (DWMWA_BORDER_COLOR, bordure)] {
        // SAFETY : hwnd est la fenêtre de l'application, valeur un COLORREF de 4 octets
        let r = unsafe { DwmSetWindowAttribute(hwnd, attribut, std::ptr::from_ref(&valeur).cast(), 4) };
        ok &= r.is_ok();
    }
    ok
}

#[cfg(not(windows))]
pub fn barre_titre(_window: &WebviewWindow, _couleurs: Option<&BarreTitre>) -> bool {
    false
}

/// Position et taille de la fenêtre (préférence `disposition.fenetre`), en
/// pixels physiques de l'écran virtuel ; `agrandie` : fenêtre maximisée.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Geometrie {
    pub x: i32,
    pub y: i32,
    pub largeur: u32,
    pub hauteur: u32,
    pub agrandie: bool,
}

/// Zone de travail d'un écran (sans la barre des tâches), pixels physiques.
#[derive(Clone, Copy, Debug)]
pub struct Zone {
    pub x: i32,
    pub y: i32,
    pub largeur: u32,
    pub hauteur: u32,
}

/// Partie visible minimale pour restaurer : la barre de titre doit rester
/// attrapable (écran débranché, résolution changée → position oubliée).
const VISIBLE_MIN: (i64, i64) = (200, 60);

/// Géométrie à restaurer, ou None si elle ne recoupe plus assez aucun écran.
/// Taille ramenée au minimum de la fenêtre, et au plus à l'écran qui la
/// contient le plus.
pub fn geometrie_acceptee(g: &Geometrie, zones: &[Zone], minimum: (u32, u32)) -> Option<Geometrie> {
    let recouvrement = |z: &Zone| {
        let l = (g.x as i64 + g.largeur as i64).min(z.x as i64 + z.largeur as i64) - (g.x as i64).max(z.x as i64);
        // barre de titre : les 60 premiers pixels de la fenêtre
        let h = (g.y as i64 + VISIBLE_MIN.1).min(z.y as i64 + z.hauteur as i64) - (g.y as i64).max(z.y as i64);
        (l.max(0), h.max(0))
    };
    let (zone, (l, h)) = zones.iter().map(|z| (z, recouvrement(z))).max_by_key(|(_, (l, h))| l * h)?;
    if l < VISIBLE_MIN.0 || h < VISIBLE_MIN.1 {
        return None;
    }
    Some(Geometrie {
        largeur: g.largeur.max(minimum.0).min(zone.largeur.max(minimum.0)),
        hauteur: g.hauteur.max(minimum.1).min(zone.hauteur.max(minimum.1)),
        ..*g
    })
}

/// Langues d'affichage préférées de l'utilisateur Windows, dans l'ordre
/// (« fr-CH », « de-DE »…) : `GetUserPreferredUILanguages` avec
/// MUI_LANGUAGE_NAME, deux appels (taille, puis liste « multi-chaîne »
/// terminée par deux zéros). Vide en cas d'échec : l'interface se rabat sur
/// les langues de WebView2.
#[cfg(windows)]
pub fn langues_systeme() -> Vec<String> {
    use windows::core::PWSTR;
    use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let mut nombre = 0u32;
    let mut taille = 0u32;
    // SAFETY : premier appel sans tampon, Windows écrit seulement la taille
    // nécessaire (en caractères) dans `taille`.
    if unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut nombre, None, &mut taille) }.is_err() || taille == 0 {
        return Vec::new();
    }
    let mut tampon = vec![0u16; taille as usize];
    // SAFETY : tampon de `taille` caractères, comme demandé par le premier appel.
    if unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut nombre, Some(PWSTR(tampon.as_mut_ptr())), &mut taille) }.is_err() {
        return Vec::new();
    }
    tampon.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

#[cfg(not(windows))]
pub fn langues_systeme() -> Vec<String> {
    Vec::new()
}

/// Version de Windows pour « À propos » et le diagnostic : « 25H2, build
/// 26300.7171 » (registre CurrentVersion ; ProductName, qui dit « Windows 10 »
/// même sous Windows 11, n'est pas lu). Vide en cas d'échec.
#[cfg(windows)]
pub fn version_windows() -> String {
    use windows::core::{w, PCWSTR};
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ};
    let cle = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    let texte = |nom: PCWSTR| -> Option<String> {
        let mut tampon = [0u16; 64];
        let mut taille = (tampon.len() * 2) as u32;
        // SAFETY : tampon de `taille` octets ; Windows y écrit une chaîne terminée par zéro.
        let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, cle, nom, RRF_RT_REG_SZ, None, Some(tampon.as_mut_ptr().cast()), Some(&mut taille)) };
        r.is_ok().then(|| String::from_utf16_lossy(&tampon[..(taille as usize / 2).saturating_sub(1)]))
    };
    let mut ubr = 0u32;
    let mut taille = 4u32;
    // SAFETY : DWORD de 4 octets.
    let ubr = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, cle, w!("UBR"), RRF_RT_REG_DWORD, None, Some((&mut ubr as *mut u32).cast()), Some(&mut taille)) }
        .is_ok()
        .then_some(ubr);
    let build = texte(w!("CurrentBuild")).unwrap_or_default();
    let build = match ubr {
        Some(u) if !build.is_empty() => format!("{build}.{u}"),
        _ => build,
    };
    match texte(w!("DisplayVersion")) {
        Some(v) if !build.is_empty() => format!("{v}, build {build}"),
        _ if !build.is_empty() => format!("build {build}"),
        _ => String::new(),
    }
}

#[cfg(not(windows))]
pub fn version_windows() -> String {
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geometrie_restauree_seulement_si_visible() {
        let ecran = Zone { x: 0, y: 0, largeur: 1920, hauteur: 1040 };
        let second = Zone { x: 1920, y: 0, largeur: 1280, hauteur: 984 };
        let g = |x, y, largeur, hauteur| Geometrie { x, y, largeur, hauteur, agrandie: false };
        let min = (1100, 700);
        // bien placée : gardée telle quelle
        assert_eq!(geometrie_acceptee(&g(100, 50, 1200, 800), &[ecran], min), Some(g(100, 50, 1200, 800)));
        // sur le second écran, débranché depuis : oubliée
        assert_eq!(geometrie_acceptee(&g(2100, 40, 1200, 800), &[ecran], min), None);
        assert!(geometrie_acceptee(&g(2100, 40, 1200, 800), &[ecran, second], min).is_some());
        // barre de titre sous le bas de l'écran : oubliée
        assert_eq!(geometrie_acceptee(&g(100, 1020, 1200, 800), &[ecran], min), None);
        // à cheval, assez visible : gardée ; trop petite : minimum ; trop grande : écran
        assert_eq!(geometrie_acceptee(&g(-300, 0, 1200, 800), &[ecran], min), Some(g(-300, 0, 1200, 800)));
        assert_eq!(geometrie_acceptee(&g(10, 10, 600, 400), &[ecran], min), Some(g(10, 10, 1100, 700)));
        assert_eq!(geometrie_acceptee(&g(0, 0, 3000, 2000), &[ecran], min), Some(g(0, 0, 1920, 1040)));
        assert_eq!(geometrie_acceptee(&g(0, 0, 1200, 800), &[], min), None);
    }

    #[test]
    #[cfg(windows)]
    fn version_de_windows_lue() {
        let v = version_windows();
        assert!(v.contains("build "), "{v}");
        println!("Windows : {v}");
    }

    #[test]
    #[cfg(windows)]
    fn langues_de_windows_lues() {
        // machine de développement en français : au moins une langue, de la forme « xx-YY »
        let l = langues_systeme();
        assert!(!l.is_empty(), "aucune langue lue");
        assert!(l.iter().all(|x| x.len() >= 2 && x.is_ascii()), "{l:?}");
        println!("langues de Windows : {l:?}");
    }

    #[test]
    #[cfg(windows)]
    fn accent_lu_au_format_hexadecimal() {
        // machine de développement : l'accent existe toujours sous Windows 10/11
        let a = accent_systeme().expect("accent Windows");
        for c in [&a.accent, &a.clair, &a.sombre] {
            assert!(flapflap_core::apparence::est_hex(c), "{c}");
        }
    }
}

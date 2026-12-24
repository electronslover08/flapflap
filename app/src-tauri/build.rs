//! Manifeste Windows de l'exécutable (`app.manifest`), repris de l'app de sauvegarde.
//!
//! Contenu :
//! - `asInvoker` : l'exécutable ne demande jamais l'élévation (aucun droit
//!   administrateur nécessaire pour piloter un port série). Désactive aussi la
//!   détection heuristique des installateurs et la virtualisation des fichiers.
//! - Contrôles communs v6 : requis par les boîtes de dialogue natives (défaut de Tauri).
//! - `supportedOS` Windows 10/11 et `longPathAware`.
//!
//! RÈGLE : le manifeste doit rester en ASCII strict, sans apostrophe ni
//! commentaire. tauri-winres le recopie ligne par ligne sous forme de chaînes
//! dans le fichier de ressources ; rc.exe convertit ces chaînes dans la page
//! de code ANSI (Windows-1252). Un « é » y devient l'octet 0xE9, invalide en
//! UTF-8 : Windows rejette alors le manifeste et l'application refuse de
//! démarrer (« configuration côte-à-côte incorrecte »). Le contrôle ci-dessous
//! arrête la compilation avant qu'un tel exécutable puisse être produit.

const MANIFEST: &str = include_str!("app.manifest");

/// Sortie d'une commande git, None si git manque ou échoue (archive sans .git).
fn git(args: &[&str]) -> Option<String> {
    let o = std::process::Command::new("git").args(args).output().ok()?;
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).trim().to_owned())
}

/// Build affiché dans « À propos » : empreinte et date **du commit** (pas
/// l'heure de compilation, qui vieillirait sans que ce script soit relancé),
/// et « modifié » si des fichiers suivis différaient du commit. Rien d'autre
/// n'est repris de git (ni dépôt distant, ni auteur).
fn infos_git() {
    let empreinte = git(&["rev-parse", "--short", "HEAD"]).unwrap_or_default();
    let date = git(&["log", "-1", "--format=%cs"]).unwrap_or_default();
    let modifie = git(&["status", "--porcelain", "--untracked-files=no"]).is_some_and(|s| !s.is_empty());
    println!("cargo:rustc-env=FLAPFLAP_GIT={empreinte}");
    println!("cargo:rustc-env=FLAPFLAP_GIT_DATE={date}");
    println!("cargo:rustc-env=FLAPFLAP_GIT_MODIFIE={modifie}");
    for f in ["../../.git/HEAD", "../../.git/index", "../../.git/refs/heads"] {
        println!("cargo:rerun-if-changed={f}");
    }
}

fn main() {
    println!("cargo:rerun-if-changed=app.manifest");
    infos_git();
    if let Some((line, text)) = MANIFEST
        .lines()
        .enumerate()
        .find(|(_, l)| !l.is_ascii() || l.contains('\'') || l.contains("<!--"))
    {
        panic!(
            "app.manifest, ligne {} : seuls l'ASCII, sans apostrophe ni commentaire, sont autorisés \
             (sinon rc.exe corrompt le manifeste et Windows refuse de lancer l'exécutable) :\n{}",
            line + 1,
            text
        );
    }
    let windows = tauri_build::WindowsAttributes::new().app_manifest(MANIFEST);
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
        .expect("échec de tauri-build");
}

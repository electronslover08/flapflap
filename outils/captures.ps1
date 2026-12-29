<#
captures.ps1 - Captures d'écran de l'application Tauri (vraie fenêtre, barre de
titre comprise), en mode --simulateur et avec un dossier temporaire de réglages :
les réglages réels (%APPDATA%\FlapFlap\) ne sont jamais touchés.

    powershell -ExecutionPolicy Bypass -File outils\captures.ps1 -Sortie <dossier>
        [-Exe app\target\release\FlapFlap.exe] [-Scenarios affichage,modules-01 | tous]
        [-Themes light,dark] [-Tailles 1100x700,1920x1080]
        [-Jeux windows] [-Langues fr] [-Texte 100]

Chaque scénario (--capture) est joué par l'interface elle-même sur le matériel
simulé (voir app/src/capture.ts) ; la fenêtre est redimensionnée à la taille
EXTÉRIEURE demandée (barre de titre comprise), puis capturée avec PrintWindow
(PW_RENDERFULLCONTENT, nécessaire pour le contenu WebView2).

Témoin : l'interface écrit capture-temoin.json (calque ouvert et attendu, textes
coupés) dans le dossier temporaire ; une capture dont le calque ne correspond
pas au scénario (clic extérieur pendant la capture) est refaite (2 essais de
plus), et les textes coupés sont listés (contrainte 8 : aucun texte tronqué).
La souris est écartée de la fenêtre pendant la capture.

Repères du mode d'emploi (guide-journal, guide-modules-choisi) : l'interface
donne la place de chaque élément à numéroter ; elle est écrite à côté de
l'image, dans <nom>.json, sous « reperes » : { clé : [x, y, largeur, hauteur] }
en pixels de l'image (barre de titre comprise).

Dossier temporaire sous C:\Users\Public : son chemin est visible à l'écran
(sauvegardes, aide, confidentialité) et ne doit pas montrer de nom de compte.

-Jeux, -Langues, -Texte : écrits dans preferences.json (lots 2 à 4) ; une
valeur par défaut (windows, fr, 100) n'ajoute rien au nom du fichier.
#>
param(
    [Parameter(Mandatory = $true)][string]$Sortie,
    # $PSScriptRoot est vide dans les valeurs par défaut sous Windows PowerShell 5.1
    [string]$Exe = "",
    [string[]]$Scenarios = @("affichage"),
    [string[]]$Themes = @("light", "dark"),
    [string[]]$Tailles = @("1100x700"),
    [string[]]$Jeux = @("windows"),
    [string[]]$Langues = @("fr"),
    [string[]]$Texte = @("100"),
    # après le témoin « prêt » : 1 s a donné une fois une image pas encore repeinte
    [int]$Attente = 2
)

$ErrorActionPreference = "Stop"
if (-not $Exe) { $Exe = Join-Path $PSScriptRoot "..\app\target\release\FlapFlap.exe" }
$TousLesScenarios = @("affichage", "journal", "relecture", "relecture-attente", "relecture-journal", "relecture-ecart", "bini-relu", "occupe", "erreur", "deconnexion", "liaison-perdue",
    "alerte", "liste", "liste-fermee", "parametres", "aide", "focus", "modules-00", "modules-01", "modules-03",
    "modules-04", "modules-05", "apparence", "apparence-editeur", "journal-langue", "modules-langue",
    "parametres-ecart", "parametres-accessibilite", "parametres-recherche", "parametres-confirmation", "parametres-langue",
    "apropos", "maj-question", "maj-disponible", "maj-telechargement", "parametres-maj", "avance-simulateur", "licences", "assistant-accueil", "assistant-panneau", "assistant-securite", "assistant-connexion", "assistant-test", "assistant-alerte", "assistant-silence", "assistant-fin",
    "bini", "bini-obsolete", "comme-en-gare", "gare-a-l-heure", "gare-retard", "gare-supprime", "gare-change-de-voie", "gare-terminus",
    "gare-aucun-train", "gare-hors-ligne", "gare-horloge", "gare-hors-ligne-horloge", "gare-apercu", "duree-affichage", "duree-au-tableau", "veille-tableau", "parametres-veille", "obsoletes-afficher", "obsoletes-signaler", "obsoletes-cacher", "obsoletes-montrees",
    "obsoletes-perso", "obsoletes-retablir", "panneau-choix", "panneau-plusieurs", "panneau-mot", "panneau-refuse", "panneau-importe", "panneau-introuvable",
    "valbourg", "valbourg-ordre", "valbourg-liste", "valbourg-modules",
    "tableau-p5v-3", "tableau-pf5v-3", "tableau-p5v-2", "tableau-p5-3", "tableau-p5-2", "tableau-p4v-3", "tableau-pf4-3-v", "tableau-p4v-2",
    "tableau-pf4-2-v", "tableau-p4v-4", "tableau-p4-3", "tableau-p3v-2", "tableau-p3v-2-double", "tableau-p3-2", "tableau-p3ev-3",
    "tableau-p2-3", "tableau-p2v-3", "tableau-pa5-3")
# listes passées « a,b » depuis une autre console : découpées ici
$Scenarios = $Scenarios -split ","
if ($Scenarios -contains "tous") { $Scenarios = $TousLesScenarios }
$Themes = $Themes -split ","
$Tailles = $Tailles -split ","
$Jeux = $Jeux -split ","
$Langues = $Langues -split ","
$Texte = $Texte -split ","

Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class Fenetre {
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint f);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
    [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int a, out RECT r, int t);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    delegate bool Rappel(IntPtr h, IntPtr p);
    [DllImport("user32.dll")] static extern bool EnumWindows(Rappel r, IntPtr p);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
    // fenêtre visible du processus dont le titre commence par `debut` (la
    // première fenêtre « visible » de Tauri est une fenêtre auxiliaire 16 x 16)
    public static IntPtr Trouver(uint pid, string debut) {
        IntPtr trouvee = IntPtr.Zero;
        EnumWindows((h, p) => {
            uint id; GetWindowThreadProcessId(h, out id);
            var t = new System.Text.StringBuilder(256); GetWindowText(h, t, 256);
            if (id == pid && IsWindowVisible(h) && t.ToString().StartsWith(debut)) { trouvee = h; return false; }
            return true;
        }, IntPtr.Zero);
        return trouvee;
    }
}
'@
[void][Fenetre]::SetProcessDpiAwarenessContext([IntPtr]-4)

$Exe = (Resolve-Path $Exe).Path
# WebView2 met au ralenti les fenêtres recouvertes : sans cela, des captures
# lancées en parallèle (plusieurs fois ce script) attendaient jusqu'à 60 s
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--disable-features=CalculateNativeWinOcclusion --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows"
New-Item -ItemType Directory -Force $Sortie | Out-Null
$racineTemp = Join-Path $env:PUBLIC "FlapFlap-captures"
$temp = Join-Path $racineTemp ([Guid]::NewGuid().ToString("N").Substring(0, 8))
New-Item -ItemType Directory -Force $temp | Out-Null
$anomalies = New-Object System.Collections.Generic.List[string]

# Une capture ; renvoie le témoin lu juste après (ou $null).
function Capturer([string]$scenario, [string]$theme, [string]$taille, [string]$jeu, [string]$langue, [string]$texte, [string]$nom) {
    $l, $h = $taille.Split("x") | ForEach-Object { [int]$_ }
    Get-ChildItem $temp | Remove-Item -Recurse -Force
    $reglages = Join-Path $temp "reglages.json"
    $journal = if ($scenario -like "*journal*") { "true" } else { "false" }
    @"
{ "version": 1, "port": "COM-SIM", "liaison": "envoi_seul", "adresse": 20, "delai_verif": 13,
  "maintenir": false, "theme": "$theme", "journal_ouvert": $journal, "composition": {} }
"@ | Set-Content -Encoding ascii $reglages
    # préférences de l'app (app/preferences/schema.json) : seulement ce qui
    # diffère des défauts. -Jeux perso : jeu personnalisé dérivé de Windows clair.
    $prefs = @{ schema_version = 1; apparence = @{} }
    if ($jeu -eq "perso") {
        $perso = Get-Content -Raw -Encoding utf8 (Join-Path $PSScriptRoot "..\app\apparence\jeux\windows-clair.json") | ConvertFrom-Json
        $perso.id = "perso-capture"
        $perso | Add-Member -NotePropertyName nom -NotePropertyValue "Vert forêt" -Force
        $perso.barre = "jeu"
        foreach ($j in "accent", "accent-texte", "selection-fond", "info", "accent-survol", "accent-appui", "titre-fond", "titre-bordure") { $perso.couleurs.$j = "#0f6b0f" }
        $perso.couleurs."titre-texte" = "#ffffff"
        $perso.couleurs.fond = "#eef3ee"
        $perso.couleurs."journal-fond" = "#eef3ee"
        $prefs.apparence.jeux_perso = @($perso)
        $prefs.apparence.jeu_clair = "perso-capture"
        $prefs.apparence.jeu_sombre = "perso-capture"
    }
    elseif ($jeu -ne "windows") { $prefs.apparence.jeu_clair = $jeu; $prefs.apparence.jeu_sombre = $jeu }
    if ($texte -ne "100") { $prefs.apparence.taille_texte = [int]$texte }
    # langue : « systeme » par défaut (Windows de ce PC : français) ; la
    # pseudo-langue demande le mode développeur
    if ($langue -ne "fr") { $prefs.general = @{ langue = $langue } }
    if ($langue -eq "pseudo") { $prefs.avance = @{ mode_developpeur = $true } }
    # tableau importé (textes connus) dont le fichier n'existe plus
    if ($scenario -eq "panneau-introuvable") { $prefs.panneau = @{ choisi_simulateur = @{ id = "valbourg-9"; gare = "Valbourg"; voie = "9"; type = "P5(3)"; textes = $true } } }
    # aucun tableau choisi (identifiant de app/src/panneau.ts, ID_A_CHOISIR)
    if ($scenario -eq "guide-panneau-aucun") { $prefs.panneau = @{ choisi_simulateur = @{ id = "choix-a-refaire"; gare = "?"; voie = $null; type = "?"; textes = $false } } }
    # tableaux inventés, lus comme un catalogue importé (dossier des réglages)
    if ($scenario -like "valbourg*" -or $scenario -eq "panneau-importe") {
        $importes = Join-Path $temp "panneaux"
        New-Item -ItemType Directory -Force $importes | Out-Null
        Copy-Item (Join-Path $PSScriptRoot "..\app\donnees-test\panneaux\*.json") $importes
    }
    $prefs | ConvertTo-Json -Depth 8 | Set-Content -Encoding utf8 (Join-Path $temp "preferences.json")

    $p = Start-Process -FilePath $Exe -PassThru `
        -ArgumentList @("--simulateur", "--reglages", "`"$reglages`"", "--capture", $scenario)
    try {
        $hwnd = [IntPtr]::Zero
        for ($i = 0; $i -lt 300 -and $hwnd -eq [IntPtr]::Zero; $i++) {
            Start-Sleep -Milliseconds 100
            $hwnd = [Fenetre]::Trouver([uint32]$p.Id, "FLAPFLAP")
        }
        if ($hwnd -eq [IntPtr]::Zero) { throw "fenêtre introuvable ($scenario)" }
        [void][Fenetre]::ShowWindow($hwnd, 9)          # SW_RESTORE (pas agrandie)
        # taille VISIBLE demandée : la fenêtre a des bords de redimensionnement
        # invisibles (cadre DWM) qu'on ajoute à la taille passée à SetWindowPos
        [void][Fenetre]::SetWindowPos($hwnd, [IntPtr]::Zero, 40, 40, $l, $h, 0x0004)
        Start-Sleep -Milliseconds 300
        $r = New-Object Fenetre+RECT
        $w0 = New-Object Fenetre+RECT
        [void][Fenetre]::DwmGetWindowAttribute($hwnd, 9, [ref]$r, 16)
        [void][Fenetre]::GetWindowRect($hwnd, [ref]$w0)
        $dx = ($w0.R - $w0.L) - ($r.R - $r.L); $dy = ($w0.B - $w0.T) - ($r.B - $r.T)
        [void][Fenetre]::SetWindowPos($hwnd, [IntPtr]::Zero, 40, 40, ($l + $dx), ($h + $dy), 0x0004)
        [void][Fenetre]::SetCursorPos(0, 0)            # souris hors de la fenêtre (posée en 40, 40)
        # attente : scénario joué jusqu'au bout (témoin « pret »), 60 s au plus,
        # puis $Attente secondes pour le rendu
        $temoinFichier = Join-Path $temp "capture-temoin.json"
        for ($i = 0; $i -lt 240; $i++) {
            Start-Sleep -Milliseconds 250
            if (Test-Path $temoinFichier) {
                try { $t = Get-Content -Raw -Encoding utf8 $temoinFichier | ConvertFrom-Json; if ($t.pret -or $t.erreur) { break } } catch {}
            }
        }
        Start-Sleep -Seconds $Attente
        # rectangle visible (sans l'ombre invisible du redimensionnement)
        $r = New-Object Fenetre+RECT
        [void][Fenetre]::DwmGetWindowAttribute($hwnd, 9, [ref]$r, 16)
        $w0 = New-Object Fenetre+RECT
        [void][Fenetre]::GetWindowRect($hwnd, [ref]$w0)
        $ox = $r.L - $w0.L; $oy = $r.T - $w0.T
        $bw = $w0.R - $w0.L; $bh = $w0.B - $w0.T
        # WebView2 peut livrer une image à moitié repeinte : on photographie
        # jusqu'à deux images identiques de suite (6 au plus : un curseur
        # clignotant change à chaque fois)
        $avant = ""
        for ($k = 0; $k -lt 6; $k++) {
            # 24 bits : PrintWindow n'écrit pas la couche alpha (image noire en PNG)
            $bmp = New-Object System.Drawing.Bitmap $bw, $bh, ([System.Drawing.Imaging.PixelFormat]::Format24bppRgb)
            $g = [System.Drawing.Graphics]::FromImage($bmp)
            $hdc = $g.GetHdc()
            $ok = [Fenetre]::PrintWindow($hwnd, $hdc, 2)   # PW_RENDERFULLCONTENT
            $g.ReleaseHdc($hdc)
            $g.Dispose()
            if (-not $ok) { throw "PrintWindow a échoué ($scenario)" }
            $flux = New-Object IO.MemoryStream
            $bmp.Save($flux, [System.Drawing.Imaging.ImageFormat]::Bmp)
            $flux.Position = 0
            $empreinte = (Get-FileHash -InputStream $flux -Algorithm MD5).Hash
            $flux.Dispose()
            if ($empreinte -eq $avant) { break }
            $avant = $empreinte
            if ($k -lt 5) { $bmp.Dispose(); Start-Sleep -Milliseconds 400 }
        }
        $temoin = if (Test-Path $temoinFichier) { Get-Content -Raw -Encoding utf8 $temoinFichier | ConvertFrom-Json } else { $null }
        $visible = $bmp.Clone((New-Object System.Drawing.Rectangle $ox, $oy, ($r.R - $r.L), ($r.B - $r.T)), $bmp.PixelFormat)
        $visible.Save($nom, [System.Drawing.Imaging.ImageFormat]::Png)
        $visible.Dispose(); $bmp.Dispose()
        if ($temoin.reperes) {
            $o = New-Object Fenetre+POINT
            [void][Fenetre]::ClientToScreen($hwnd, [ref]$o)
            $places = [ordered]@{}
            foreach ($x in $temoin.reperes.PSObject.Properties) { $places[$x.Name] = @(($x.Value[0] + $o.X - $r.L), ($x.Value[1] + $o.Y - $r.T), $x.Value[2], $x.Value[3]) }
            [IO.File]::WriteAllText([IO.Path]::ChangeExtension($nom, ".json"), (@{ reperes = $places } | ConvertTo-Json -Depth 4))
        }
        "{0}  ({1} x {2})" -f $nom, ($r.R - $r.L), ($r.B - $r.T) | Write-Host
        return $temoin
    }
    finally {
        Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
        $p.WaitForExit()
        # les processus WebView2 de cette instance libèrent leur dossier de données
        Start-Sleep -Seconds 1
    }
}

try {
    foreach ($scenario in $Scenarios) {
        foreach ($theme in $Themes) {
            foreach ($taille in $Tailles) {
                foreach ($jeu in $Jeux) {
                    foreach ($langue in $Langues) {
                        foreach ($texte in $Texte) {
                            $suffixe = ""
                            if ($jeu -ne "windows") { $suffixe += "-$jeu" }
                            if ($langue -ne "fr") { $suffixe += "-$langue" }
                            if ($texte -ne "100") { $suffixe += "-t$texte" }
                            $nom = Join-Path $Sortie ("{0}-{1}-{2}{3}.png" -f $scenario, $theme, $taille, $suffixe)
                            for ($essai = 1; $essai -le 3; $essai++) {
                                try { $temoin = Capturer $scenario $theme $taille $jeu $langue $texte $nom }
                                catch {
                                    Write-Host "  $($_.Exception.Message) : nouvel essai"
                                    if ($essai -eq 3) { $anomalies.Add("$nom : $($_.Exception.Message)") }
                                    continue
                                }
                                if (-not $temoin) { $anomalies.Add("$nom : pas de témoin"); break }
                                if ($temoin.erreur) { $anomalies.Add("$nom : $($temoin.erreur)"); break }
                                if ($temoin.calque -eq $temoin.attendu) { break }
                                Write-Host "  état inattendu (calque $($temoin.calque), attendu $($temoin.attendu)) : nouvel essai"
                                if ($essai -eq 3) { $anomalies.Add("$nom : calque $($temoin.calque) au lieu de $($temoin.attendu)") }
                            }
                            if ($temoin -and $temoin.debordements) {
                                foreach ($d in $temoin.debordements) { $anomalies.Add("$nom : $d") }
                            }
                        }
                    }
                }
            }
        }
    }
}
finally {
    Remove-Item -Recurse -Force $temp -ErrorAction SilentlyContinue
    # dossier commun aux séries lancées en parallèle : retiré par la dernière
    if ((Test-Path $racineTemp) -and -not (Get-ChildItem $racineTemp)) { Remove-Item $racineTemp }
}

if ($anomalies.Count) {
    Write-Host ""
    Write-Host "ANOMALIES ($($anomalies.Count)) :"
    $anomalies | ForEach-Object { Write-Host "  $_" }
}
else { Write-Host "Aucune anomalie (calques attendus, aucun texte coupé)." }

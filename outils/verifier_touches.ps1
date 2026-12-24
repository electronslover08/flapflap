<#
verifier_touches.ps1 - Vérifie sur la vraie fenêtre (WebView2) les raccourcis
clavier et le blocage des touches du navigateur (lot 5), en mode --simulateur
avec un dossier temporaire de réglages (les réglages réels ne sont pas touchés).

    powershell -ExecutionPolicy Bypass -File outils\verifier_touches.ps1
        [-Exe app\target\release\FlapFlap.exe] [-Images <dossier>]

La fenêtre est mise au premier plan et reçoit de VRAIES frappes (keybd_event avec code de balayage,
comme un clavier) : ne pas toucher clavier ni souris pendant ~30 s.
Rechargement détecté par le témoin de capture : « chargement »
(performance.timeOrigin) change si WebView2 recharge la page. -Images : copies
d'écran après un clic droit (menu contextuel attendu absent), à regarder.

Code de sortie : 0 si tout est conforme, 1 sinon.
#>
param(
    [string]$Exe = "",
    [string]$Images = ""
)

$ErrorActionPreference = "Stop"
if (-not $Exe) { $Exe = Join-Path $PSScriptRoot "..\app\target\release\FlapFlap.exe" }
$Exe = (Resolve-Path $Exe).Path

Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class Touches {
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int n);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint code, uint type);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int dx, int dy, uint data, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
    [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int a, out RECT r, int t);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    delegate bool Rappel(IntPtr h, IntPtr p);
    [DllImport("user32.dll")] static extern bool EnumWindows(Rappel r, IntPtr p);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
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
[void][Touches]::SetProcessDpiAwarenessContext([IntPtr]-4)

$temp = Join-Path ([IO.Path]::GetTempPath()) ("flapflap-touches-" + [Guid]::NewGuid())
New-Item -ItemType Directory -Force $temp | Out-Null
if ($Images) { New-Item -ItemType Directory -Force $Images | Out-Null }
$reglages = Join-Path $temp "reglages.json"
@"
{ "version": 1, "port": "COM-SIM", "liaison": "relecture", "adresse": 20, "delai_verif": 13,
  "maintenir": false, "theme": "light", "journal_ouvert": false, "composition": {} }
"@ | Set-Content -Encoding ascii $reglages
$temoinFichier = Join-Path $temp "capture-temoin.json"
$echecs = New-Object System.Collections.Generic.List[string]

function Temoin { try { Get-Content -Raw -Encoding utf8 $temoinFichier | ConvertFrom-Json } catch { $null } }

$p = Start-Process -FilePath $Exe -PassThru -ArgumentList @("--simulateur", "--reglages", "`"$reglages`"", "--capture", "touches")
try {
    $hwnd = [IntPtr]::Zero
    for ($i = 0; $i -lt 300 -and $hwnd -eq [IntPtr]::Zero; $i++) {
        Start-Sleep -Milliseconds 100
        $hwnd = [Touches]::Trouver([uint32]$p.Id, "FLAPFLAP")
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw "fenêtre introuvable" }
    [void][Touches]::ShowWindow($hwnd, 9)
    [void][Touches]::SetWindowPos($hwnd, [IntPtr]::Zero, 40, 40, 1100, 700, 0x0004)
    for ($i = 0; $i -lt 240; $i++) {
        Start-Sleep -Milliseconds 250
        $t = Temoin
        if ($t -and $t.pret) { break }
    }
    $depart = Temoin
    if (-not $depart -or -not $depart.pret) { throw "scénario « touches » pas prêt" }
    if ($null -eq $depart.chargement) { throw "témoin sans « chargement » (exécutable trop ancien ?)" }

    function Set-PremierPlan([switch]$SansClic) {
        if ([Touches]::GetForegroundWindow() -ne $hwnd) {
            # SetForegroundWindow n'est permis qu'au processus qui a produit la
            # dernière entrée : un déplacement nul de la souris suffit (une
            # pression d'Alt ouvrait le mode menu, qui avalait la frappe suivante)
            [Touches]::mouse_event(0x0001, 0, 0, 0, [UIntPtr]::Zero)
            [void][Touches]::SetForegroundWindow($hwnd)
            Start-Sleep -Milliseconds 300
            if ([Touches]::GetForegroundWindow() -ne $hwnd) { throw "fenêtre pas au premier plan" }
            $script:focus = $false
        }
        if (-not $script:focus -and -not $SansClic) {
            # clic gauche dans une zone vide (sous la composition) : focus de
            # WebView2 assuré (après un rechargement, la page l'a perdu)
            $r = New-Object Touches+RECT
            [void][Touches]::DwmGetWindowAttribute($hwnd, 9, [ref]$r, 16)
            [void][Touches]::SetCursorPos($r.R - 60, $r.B - 120)
            [Touches]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
            [Touches]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
            [void][Touches]::SetCursorPos(0, 0)
            Start-Sleep -Milliseconds 500
            $script:focus = $true
        }
    }

    # une frappe, puis le témoin (réécrit toutes les 500 ms) ; $attente : la
    # page rechargée met plus d'une seconde à réécrire le témoin (mesuré : un
    # rechargement par F5 vu seulement deux frappes plus loin avec 1,3 s)
    # frappe réelle (keybd_event) AVEC code de balayage, comme un clavier :
    # SendKeys n'en donne pas (KeyboardEvent.code vide, mesuré) ; $vk : codes
    # de touche virtuelle, modificateurs d'abord (0x11 Ctrl, 0x10 Maj, 0x12 Alt)
    function Send-Touches([int[]]$vk) {
        $etendues = @(0x25, 0x26, 0x27, 0x28, 0x2D, 0x2E, 0x24, 0x23, 0x21, 0x22)
        foreach ($v in $vk) {
            $f = if ($etendues -contains $v) { 1 } else { 0 }
            [Touches]::keybd_event([byte]$v, [byte][Touches]::MapVirtualKey([uint32]$v, 0), $f, [UIntPtr]::Zero)
            Start-Sleep -Milliseconds 30
        }
        foreach ($v in $vk[($vk.Length - 1)..0]) {
            $f = 2 + $(if ($etendues -contains $v) { 1 } else { 0 })
            [Touches]::keybd_event([byte]$v, [byte][Touches]::MapVirtualKey([uint32]$v, 0), $f, [UIntPtr]::Zero)
            Start-Sleep -Milliseconds 30
        }
    }

    function Frapper([int[]]$touches, [string]$nom, [int]$attente = 1300) {
        Set-PremierPlan
        Send-Touches $touches
        $t = $null
        for ($ms = 0; $ms -lt $attente; $ms += 250) {
            Start-Sleep -Milliseconds 250
            $t = Temoin
            if ($t -and $t.chargement -ne $depart.chargement) { break }
        }
        $script:recharge = $t.chargement -ne $depart.chargement
        if ($recharge) {
            $echecs.Add("$nom : page RECHARGÉE")
            # nouvelle référence : attendre le scénario rejoué
            for ($i = 0; $i -lt 120; $i++) { Start-Sleep -Milliseconds 250; $t = Temoin; if ($t.pret) { break } }
            $script:depart = $t
            $script:focus = $false   # la page rechargée n'a plus le focus
        }
        return $t
    }

    function Verifier([string]$nom, [bool]$ok, [string]$detail) {
        Write-Host ("{0,-28} {1}  {2}" -f $nom, $(if ($ok) { "ok" } else { "ÉCHEC" }), $detail)
        if (-not $ok) {
            $echecs.Add("$nom : $detail")
            # touches vues par la page (C+ Ctrl, A+ Alt, M+ Maj ; touche/code=action)
            Write-Host ("    touches reçues : " + ((Temoin).touches -join "  "))
        }
    }

    $CTRL = 0x11; $MAJ = 0x10; $ALT = 0x12
    # focus clavier SANS clic : au lancement, puis après activation de la
    # fenêtre (un utilisateur au clavier seul doit pouvoir s'en servir)
    Write-Host ("au lancement                 premier plan {0}, focus de la page {1}" -f ([Touches]::GetForegroundWindow() -eq $hwnd), $depart.focus)
    Set-PremierPlan -SansClic
    Start-Sleep -Milliseconds 700
    $t = Temoin
    Verifier "focus après activation" ($t.focus -eq $true) "document.hasFocus() $($t.focus)"
    Send-Touches @($CTRL, 0x4A)
    Start-Sleep -Milliseconds 1300
    $t = Temoin
    Verifier "Ctrl+J sans clic" ($t.journal -eq $true) "journal $($t.journal)"
    if ($t.journal) { Send-Touches @($CTRL, 0x4A); Start-Sleep -Milliseconds 800 }

    # touches du navigateur : aucune ne doit recharger la page
    foreach ($k in @(@(@(0x74), "F5"), @(@($CTRL, 0x52), "Ctrl+R"), @(@($CTRL, $MAJ, 0x52), "Ctrl+Maj+R"), @(@($CTRL, 0x74), "Ctrl+F5"), @(@($ALT, 0x25), "Alt+Gauche"))) {
        [void](Frapper $k[0] $k[1] 4000)
        Write-Host ("{0,-28} {1}" -f $k[1], $(if ($recharge) { "ÉCHEC  page rechargée" } else { "ok  pas de rechargement (4 s)" }))
    }
    # recherche et impression : ni barre ni dialogue attendus ; Échap au cas où
    foreach ($k in @(@(@($CTRL, 0x46), "Ctrl+F"), @(@($CTRL, 0x50), "Ctrl+P"))) {
        [void](Frapper $k[0] $k[1])
        if ($Images) {
            $r = New-Object Touches+RECT
            [void][Touches]::DwmGetWindowAttribute($hwnd, 9, [ref]$r, 16)
            $bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
            $g = [System.Drawing.Graphics]::FromImage($bmp)
            $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size)
            $g.Dispose()
            $bmp.Save((Join-Path $Images ("touche-" + $k[1].Replace("+", "-") + ".png")), [System.Drawing.Imaging.ImageFormat]::Png)
            $bmp.Dispose()
        }
        Send-Touches @(0x1B)
        Start-Sleep -Milliseconds 400
    }

    # raccourcis de l'application (0x31/0x32 : chiffres 1/2 ; 0xBC : virgule)
    $t = Frapper @($CTRL, 0x32) "Ctrl+2"; Verifier "Ctrl+2 -> Modules" ($t.vue -eq "modules") "vue $($t.vue)"
    $t = Frapper @($CTRL, 0x31) "Ctrl+1"; Verifier "Ctrl+1 -> Affichage" ($t.vue -eq "affichage") "vue $($t.vue)"
    $t = Frapper @($CTRL, 0x4A) "Ctrl+J"; Verifier "Ctrl+J -> journal ouvert" ($t.journal -eq $true) "journal $($t.journal)"
    $t = Frapper @($CTRL, 0x4A) "Ctrl+J"; Verifier "Ctrl+J -> journal fermé" ($t.journal -eq $false) "journal $($t.journal)"
    $t = Frapper @(0x70) "F1"; Verifier "F1 -> aide" ($t.calque -eq "aide") "calque $($t.calque)"
    $t = Frapper @(0x70) "F1"; Verifier "F1 -> aide fermée" ($null -eq $t.calque) "calque $($t.calque)"
    $t = Frapper @($CTRL, 0xBC) "Ctrl+,"; Verifier "Ctrl+, -> Paramètres" ($t.parametres -eq $true) "parametres $($t.parametres)"
    $t = Frapper @($CTRL, 0x31) "Ctrl+1"; Verifier "Ctrl+1 ignoré (Paramètres)" ($t.parametres -eq $true -and $t.vue -eq "affichage") "parametres $($t.parametres), vue $($t.vue)"
    $t = Frapper @($CTRL, 0xBC) "Ctrl+,"; Verifier "Ctrl+, -> fermés" ($t.parametres -eq $false) "parametres $($t.parametres)"
    $avant = $t.lignes
    $t = Frapper @($CTRL, 0x0D) "Ctrl+Entrée"
    for ($i = 0; $i -lt 20 -and $t.lignes -le $avant; $i++) { Start-Sleep -Milliseconds 500; $t = Temoin }
    Verifier "Ctrl+Entrée -> envoi" ($t.lignes -gt $avant) "lignes du journal $avant -> $($t.lignes)"
    Start-Sleep -Seconds 2
    $avant = (Temoin).lignes
    $t = Frapper @($CTRL, 0x4C) "Ctrl+L"
    for ($i = 0; $i -lt 20 -and $t.lignes -le $avant; $i++) { Start-Sleep -Milliseconds 500; $t = Temoin }
    Verifier "Ctrl+L -> lecture" ($t.lignes -gt $avant) "lignes du journal $avant -> $($t.lignes)"

    # menu contextuel : clic droit (x, y : dans la fenêtre visible de 1100 x 700
    # environ), copie de l'écran autour (le menu peut déborder de la fenêtre)
    function Test-ClicDroit([int]$x, [int]$y, [string]$nom, [string]$attendu) {
        Set-PremierPlan
        $r = New-Object Touches+RECT
        [void][Touches]::DwmGetWindowAttribute($hwnd, 9, [ref]$r, 16)
        [void][Touches]::SetCursorPos($r.L + $x, $r.T + $y)
        [Touches]::mouse_event(0x0008, 0, 0, 0, [UIntPtr]::Zero)   # droit enfoncé
        [Touches]::mouse_event(0x0010, 0, 0, 0, [UIntPtr]::Zero)   # droit relâché
        Start-Sleep -Milliseconds 800
        $bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L + 300), ($r.B - $r.T + 300)
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        $g.CopyFromScreen($r.L, $r.T, 0, 0, $bmp.Size)
        $g.Dispose()
        $bmp.Save((Join-Path $Images "$nom.png"), [System.Drawing.Imaging.ImageFormat]::Png)
        $bmp.Dispose()
        # pas d'Échap : il refermerait la page Paramètres ; un menu éventuel
        # se ferme au clic suivant
        [void][Touches]::SetCursorPos(0, 0)
        Start-Sleep -Milliseconds 300
        Write-Host ("{0,-28} {1} ({2})" -f $nom, (Join-Path $Images "$nom.png"), $attendu)
    }
    function Invoke-Clic([int]$x, [int]$y, [int]$fois = 1) {
        $r = New-Object Touches+RECT
        [void][Touches]::DwmGetWindowAttribute($hwnd, 9, [ref]$r, 16)
        [void][Touches]::SetCursorPos($r.L + $x, $r.T + $y)
        for ($i = 0; $i -lt $fois; $i++) {
            [Touches]::mouse_event(0x0002, 0, 0, 0, [UIntPtr]::Zero)
            [Touches]::mouse_event(0x0004, 0, 0, 0, [UIntPtr]::Zero)
            Start-Sleep -Milliseconds 60
        }
        Start-Sleep -Milliseconds 500
    }
    if ($Images) {
        $r = New-Object Touches+RECT
        [void][Touches]::DwmGetWindowAttribute($hwnd, 9, [ref]$r, 16)
        Test-ClicDroit ($r.R - $r.L - 60) ($r.B - $r.T - 120) "clic-droit" "menu attendu absent"
        # Paramètres : champ de recherche, puis À propos, numéro de version
        # sélectionné (menus du navigateur mesurés là aussi : désactivés partout)
        [void](Frapper @($CTRL, 0xBC) "Ctrl+,")
        Test-ClicDroit 600 107 "clic-droit-champ" "menu attendu absent"
        Invoke-Clic 90 436
        Invoke-Clic 300 291 2
        Test-ClicDroit 300 291 "clic-droit-selection" "menu attendu absent"
        [void](Frapper @($CTRL, 0xBC) "Ctrl+,")
    }
    $fin = Temoin
    Verifier "aucun rechargement" ($fin.chargement -eq $depart.chargement -and $echecs.Count -eq 0) ""
}
finally {
    if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
    Start-Sleep -Milliseconds 300
    Remove-Item -Recurse -Force $temp -ErrorAction SilentlyContinue
}

if ($echecs.Count) {
    Write-Host "`n$($echecs.Count) écart(s) :"
    $echecs | ForEach-Object { Write-Host "  $_" }
    exit 1
}
Write-Host "`nTout est conforme."
exit 0

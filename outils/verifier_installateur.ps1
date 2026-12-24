<#
verifier_installateur.ps1 - Captures des premières pages de l'installateur NSIS
(lot 6) : sélecteur de langue (s'il est affiché), accueil, choix du dossier.
N'INSTALLE JAMAIS : arrêt au plus tard sur « Installer », processus tué. Si
FLAPFLAP est déjà installé, arrêt sur la page 2 (« Désinstaller avant
d'installer ») : son bouton « Suivant » lance le désinstallateur.

    powershell -ExecutionPolicy Bypass -File outils\verifier_installateur.ps1 -Sortie <dossier>
        [-Setup app\target\release\bundle\nsis\FLAPFLAP_<version>_x64-setup.exe]
        [-Langue Deutsch] [-OublierLangue]

Avance par le bouton « Suivant / OK » (WM_COMMAND, identifiant 1, envoyé à la
fenêtre : ni clavier ni souris). Regarder les images : langues proposées,
accents (é, ü, « »), aucune page de licence (retirée en 0.6.0).

-Langue : nom affiché dans le sélecteur (Français, Deutsch, Italiano,
English), choisi par CB_SETCURSEL.
-OublierLangue : NSIS saute le sélecteur quand une langue est mémorisée
(HKCU\Software\<éditeur>\FLAPFLAP, valeur « Installer Language », écrite par
une installation précédente). La valeur est sauvegardée (fichier .reg dans
-Sortie), retirée le temps de l'essai, puis remise et relue (finally).
#>
param(
    [Parameter(Mandatory = $true)][string]$Sortie,
    [string]$Setup = "",
    [string]$Langue = "",
    [switch]$OublierLangue
)

$ErrorActionPreference = "Stop"
if (-not $Setup) {
    $Setup = (Get-ChildItem (Join-Path $PSScriptRoot "..\app\target\release\bundle\nsis") -Filter "*-setup.exe" | Sort-Object LastWriteTime | Select-Object -Last 1).FullName
}
New-Item -ItemType Directory -Force $Sortie | Out-Null
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices;
public static class Installateur {
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint f);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern IntPtr PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr v);
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
    delegate bool Rappel(IntPtr h, IntPtr p);
    [DllImport("user32.dll")] static extern bool EnumWindows(Rappel r, IntPtr p);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, System.Text.StringBuilder s, int n);
    [DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr apres, string classe, string titre);
    // texte d'un contrôle d'un AUTRE processus : WM_GETTEXT, CB_GETLBTEXT
    // (GetWindowText y rend une chaîne vide)
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, System.Text.StringBuilder l);
    [DllImport("user32.dll", EntryPoint = "SendMessageW")] public static extern IntPtr SendMessageI(IntPtr h, uint m, IntPtr w, IntPtr l);
    public static List<IntPtr> Fenetres(uint pid) {
        var l = new List<IntPtr>();
        EnumWindows((h, p) => { uint id; GetWindowThreadProcessId(h, out id); if (id == pid && IsWindowVisible(h)) l.Add(h); return true; }, IntPtr.Zero);
        return l;
    }
}
'@
[void][Installateur]::SetProcessDpiAwarenessContext([IntPtr]-4)

function Get-Fenetre([uint32]$id) {
    # la plus grande fenêtre visible du processus
    $meilleure = [IntPtr]::Zero; $aire = 0
    foreach ($h in [Installateur]::Fenetres($id)) {
        $r = New-Object Installateur+RECT
        [void][Installateur]::GetWindowRect($h, [ref]$r)
        $a = ($r.R - $r.L) * ($r.B - $r.T)
        if ($a -gt $aire) { $aire = $a; $meilleure = $h }
    }
    return $meilleure
}

function Save-Capture([IntPtr]$h, [string]$nom) {
    $r = New-Object Installateur+RECT
    [void][Installateur]::GetWindowRect($h, [ref]$r)
    $bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T), ([System.Drawing.Imaging.PixelFormat]::Format24bppRgb)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $hdc = $g.GetHdc(); [void][Installateur]::PrintWindow($h, $hdc, 2); $g.ReleaseHdc($hdc); $g.Dispose()
    $chemin = Join-Path $Sortie "$nom.png"
    $bmp.Save($chemin, [System.Drawing.Imaging.ImageFormat]::Png); $bmp.Dispose()
    $t = New-Object System.Text.StringBuilder 256; [void][Installateur]::GetWindowText($h, $t, 256)
    Write-Host ("{0,-24} « {1} »  {2}" -f $nom, $t.ToString(), $chemin)
}

# ------------------------------------------------- langue mémorisée par NSIS
$cleLangue = $null; $sauvegarde = $null; $genre = $null
if ($OublierLangue) {
    $cleLangue = Get-ChildItem HKCU:\Software -ErrorAction SilentlyContinue |
        ForEach-Object { Join-Path $_.PSPath "FLAPFLAP" } |
        Where-Object { (Test-Path $_) -and ((Get-Item $_).GetValueNames() -contains "Installer Language") } |
        Select-Object -First 1
    if ($cleLangue) {
        $item = Get-Item $cleLangue
        $sauvegarde = $item.GetValue("Installer Language")
        $genre = $item.GetValueKind("Installer Language")
        $fichier = Join-Path $Sortie "installer-language-sauvegarde.reg"
        & reg.exe export ($item.Name) $fichier /y | Out-Null
        Remove-ItemProperty -Path $cleLangue -Name "Installer Language"
        Write-Host "langue mémorisée retirée le temps de l'essai : $sauvegarde ($genre), sauvegarde $fichier"
    }
    else { Write-Host "aucune langue mémorisée : rien à retirer" }
}

$prefixe = "installateur-" + $(if ($Langue) { $Langue.ToLower() + "-" } else { "" })
Write-Host "installateur : $Setup"
$p = Start-Process -FilePath $Setup -PassThru
try {
    $pages = @("page-1", "page-2", "page-3")
    # déjà installé : « Suivant » de la page 2 lancerait le désinstallateur
    if (Test-Path "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\FLAPFLAP") {
        $pages = @("page-1", "page-2")
        Write-Host "FLAPFLAP déjà installé : arrêt sur la page 2"
    }
    for ($i = 0; $i -lt $pages.Count; $i++) {
        $h = [IntPtr]::Zero
        for ($k = 0; $k -lt 60 -and $h -eq [IntPtr]::Zero; $k++) { Start-Sleep -Milliseconds 250; $h = Get-Fenetre ([uint32]$p.Id) }
        if ($h -eq [IntPtr]::Zero) { throw "aucune fenêtre ($($pages[$i]))" }
        Start-Sleep -Milliseconds 1200
        $h = Get-Fenetre ([uint32]$p.Id)
        # sélecteur de langue : une liste déroulante dans la fenêtre
        $liste = [Installateur]::FindWindowEx($h, [IntPtr]::Zero, "ComboBox", $null)
        if ($liste -ne [IntPtr]::Zero) {
            $n = [int][Installateur]::SendMessageI($liste, 0x0146, [IntPtr]::Zero, [IntPtr]::Zero)   # CB_GETCOUNT
            $noms = @()
            for ($j = 0; $j -lt $n; $j++) {
                $b = New-Object System.Text.StringBuilder 64
                [void][Installateur]::SendMessage($liste, 0x0148, [IntPtr]$j, $b)                    # CB_GETLBTEXT
                $noms += $b.ToString()
            }
            Write-Host ("    sélecteur de langue : " + ($noms -join ", "))
            if ($Langue) {
                $idx = [array]::IndexOf($noms, $Langue)
                if ($idx -lt 0) { throw "langue « $Langue » absente du sélecteur" }
                [void][Installateur]::SendMessageI($liste, 0x014E, [IntPtr]$idx, [IntPtr]::Zero)      # CB_SETCURSEL
                Start-Sleep -Milliseconds 300
            }
        }
        Save-Capture $h ($prefixe + $pages[$i])
        if ($i -lt $pages.Count - 1) {
            # garde-fou : jamais « J'accepte » ni « Installer » (libellé du bouton 1)
            $b = New-Object System.Text.StringBuilder 128
            [void][Installateur]::SendMessage([Installateur]::GetDlgItem($h, 1), 0x000D, [IntPtr]128, $b)   # WM_GETTEXT
            Write-Host "    bouton 1 : « $($b.ToString()) »"
            if (-not $b.ToString()) { Write-Host "arrêt : libellé illisible"; break }
            # « J'a&ccepte » : la lettre soulignée est précédée de « & »
            if ($b.ToString().Replace("&", "") -match "(?i)accept|accett|akzept|annehm|agree|install") { Write-Host "arrêt : bouton « $($b.ToString()) »"; break }
            [void][Installateur]::PostMessage($h, 0x0111, [IntPtr]1, [IntPtr]::Zero)   # WM_COMMAND, IDOK : Suivant / OK
            Start-Sleep -Milliseconds 1500
        }
    }
}
finally {
    # jamais au-delà du bouton « Installer » : rien n'est installé
    if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
    if ($cleLangue -and $null -ne $sauvegarde) {
        Start-Sleep -Milliseconds 500
        New-ItemProperty -Path $cleLangue -Name "Installer Language" -Value $sauvegarde -PropertyType $genre -Force | Out-Null
        $relu = (Get-Item $cleLangue).GetValue("Installer Language")
        Write-Host ("langue mémorisée remise : {0} ({1})" -f $relu, $(if ("$relu" -eq "$sauvegarde") { "identique" } else { "DIFFÉRENTE" }))
    }
}

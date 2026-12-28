<#
verifier_assistant.ps1 - Vérifie sur la vraie fenêtre que passer l'assistant de
démarrage (touche Échap, à l'étape 1 puis à l'étape 2 « Ta gare et ton
tableau ») n'écrit que la préférence general.assistant_fait : reglages.json
(partagé avec Python) reste identique à l'octet près, et le tableau reste
celui de Sierre, valeur par défaut. Mode --simulateur, dossier temporaire
(réglages réels intacts).

    powershell -ExecutionPolicy Bypass -File outils\verifier_assistant.ps1
        [-Exe app\target\release\FlapFlap.exe]

Ne pas toucher clavier ni souris pendant ~30 s ; le script s'arrête sans rien
taper si la fenêtre n'est pas au premier plan. Code de sortie 0 si conforme.
#>
param([string]$Exe = "")

$ErrorActionPreference = "Stop"
if (-not $Exe) { $Exe = Join-Path $PSScriptRoot "..\app\target\release\FlapFlap.exe" }
$Exe = (Resolve-Path $Exe).Path
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class Assistant {
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint code, uint type);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int dx, int dy, uint data, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint f);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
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

$echecs = New-Object System.Collections.Generic.List[string]
function Verifier([string]$nom, [bool]$ok, [string]$detail) {
    Write-Host ("{0,-44} {1}  {2}" -f $nom, $(if ($ok) { "ok" } else { "ÉCHEC" }), $detail)
    if (-not $ok) { $echecs.Add("$nom : $detail") }
}

# Frappes envoyées à la fenêtre $hwnd, jamais à une autre : le premier plan est
# vérifié avant chaque touche.
function Envoyer([IntPtr]$hwnd, [int[]]$touches) {
    if ([Assistant]::GetForegroundWindow() -ne $hwnd) {
        [Assistant]::mouse_event(0x0001, 0, 0, 0, [UIntPtr]::Zero)
        [void][Assistant]::SetForegroundWindow($hwnd)
        Start-Sleep -Milliseconds 400
    }
    foreach ($vk in $touches) {
        if ([Assistant]::GetForegroundWindow() -ne $hwnd) { throw "fenêtre pas au premier plan : rien n'est tapé" }
        [Assistant]::keybd_event([byte]$vk, [byte][Assistant]::MapVirtualKey([uint32]$vk, 0), 0, [UIntPtr]::Zero)
        [Assistant]::keybd_event([byte]$vk, [byte][Assistant]::MapVirtualKey([uint32]$vk, 0), 2, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 250
    }
}

# Un passage : assistant ouvert (scénario de capture), touches $avancer
# jusqu'à l'étape $etape, puis fermé par la touche $vk (0x1B Échap ; « Passer »
# et « Commencer » ferment le dialogue par le même chemin, testé par Vitest).
function Passer([string]$nom, [int]$vk, [int[]]$avancer = @(), [string]$etape = "accueil") {
    $temp = Join-Path ([IO.Path]::GetTempPath()) ("flapflap-assistant-" + [Guid]::NewGuid())
    New-Item -ItemType Directory -Force $temp | Out-Null
    $reglages = Join-Path $temp "reglages.json"
    # écrit comme Python le ferait (aucun port : premier lancement)
    [IO.File]::WriteAllText($reglages, "{`n  `"version`": 1,`n  `"port`": `"`",`n  `"theme`": `"light`"`n}`n")
    $avant = (Get-FileHash $reglages).Hash
    $prefs = Join-Path $temp "preferences.json"
    $temoinFichier = Join-Path $temp "capture-temoin.json"
    $p = Start-Process -FilePath $Exe -PassThru -ArgumentList @("--simulateur", "--reglages", "`"$reglages`"", "--capture", "assistant-accueil")
    try {
        $hwnd = [IntPtr]::Zero
        for ($i = 0; $i -lt 300 -and $hwnd -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 100; $hwnd = [Assistant]::Trouver([uint32]$p.Id, "FLAPFLAP") }
        if ($hwnd -eq [IntPtr]::Zero) { throw "fenêtre introuvable" }
        $t = $null
        for ($i = 0; $i -lt 240; $i++) {
            Start-Sleep -Milliseconds 250
            try { $t = Get-Content -Raw -Encoding utf8 $temoinFichier | ConvertFrom-Json } catch { $t = $null }
            if ($t -and $t.pret) { break }
        }
        Verifier "$nom : assistant ouvert" ($t.assistant -eq "accueil") "étape $($t.assistant)"
        Verifier "$nom : préférences pas encore écrites" (-not (Test-Path $prefs)) ""
        if ($avancer.Count) {
            Envoyer $hwnd $avancer
            for ($i = 0; $i -lt 20; $i++) {
                Start-Sleep -Milliseconds 250
                try { $t = Get-Content -Raw -Encoding utf8 $temoinFichier | ConvertFrom-Json } catch {}
                if ($t.assistant -eq $etape) { break }
            }
            Verifier "$nom : étape atteinte au clavier" ($t.assistant -eq $etape) "étape $($t.assistant)"
            Verifier "$nom : toujours rien d'écrit" (-not (Test-Path $prefs)) ""
        }
        Envoyer $hwnd @($vk)
        $ferme = $false
        for ($i = 0; $i -lt 20; $i++) {
            Start-Sleep -Milliseconds 250
            try { $t = Get-Content -Raw -Encoding utf8 $temoinFichier | ConvertFrom-Json } catch {}
            if ($null -eq $t.assistant -and (Test-Path $prefs)) { $ferme = $true; break }
        }
        Verifier "$nom : assistant fermé" $ferme "étape $($t.assistant)"
        Verifier "$nom : reglages.json identique (octets)" ((Get-FileHash $reglages).Hash -eq $avant) ""
        if (Test-Path $prefs) {
            $json = Get-Content -Raw -Encoding utf8 $prefs | ConvertFrom-Json
            Verifier "$nom : general.assistant_fait = true" ($json.general.assistant_fait -eq $true) ($json.general | ConvertTo-Json -Compress)
            Verifier "$nom : tableau inchangé (Sierre, par défaut)" ($json.panneau.choisi.id -eq "sierre-voie-3") "panneau.choisi $($json.panneau.choisi.id)"
            $cles = @($json.PSObject.Properties.Name | Where-Object { $_ -ne "schema_version" })
            $autres = @($json.general.PSObject.Properties.Name | Where-Object { $_ -ne "assistant_fait" })
            Write-Host ("    preferences.json : sections {0} ; général : {1}" -f ($cles -join ", "), $(if ($autres.Count) { $autres -join ", " } else { "rien d'autre" }))
        }
        else { Verifier "$nom : preferences.json écrit" $false "absent" }
    }
    finally {
        if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
        Start-Sleep -Milliseconds 300
        Remove-Item -Recurse -Force $temp -ErrorAction SilentlyContinue
    }
}

Passer "Échap" 0x1B
# Tab x 6 depuis le titre : langue, mode, mises à jour, simulateur, « Passer », « Suivant »
Passer "Étape 2" 0x1B @(0x09, 0x09, 0x09, 0x09, 0x09, 0x09, 0x0D) "panneau"

# Premier lancement sur le VRAI matériel (sans --simulateur ni --capture,
# dossier temporaire, aucun port enregistré) : l'assistant s'ouvre seul ;
# Tab x 4 depuis le titre (langue, mode, mises à jour, « Essayer avec le simulateur ») puis
# Entrée : relance avec --simulateur, ce processus se ferme. Rien n'est
# connecté (seule la liste des ports est lue).
function Relancer {
    $temp = Join-Path ([IO.Path]::GetTempPath()) ("flapflap-assistant-" + [Guid]::NewGuid())
    New-Item -ItemType Directory -Force $temp | Out-Null
    $reglages = Join-Path $temp "reglages.json"
    [IO.File]::WriteAllText($reglages, "{`n  `"version`": 1,`n  `"port`": `"`",`n  `"theme`": `"light`"`n}`n")
    $p = Start-Process -FilePath $Exe -PassThru -ArgumentList @("--reglages", "`"$reglages`"")
    $nouveau = $null
    try {
        $hwnd = [IntPtr]::Zero
        for ($i = 0; $i -lt 300 -and $hwnd -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 100; $hwnd = [Assistant]::Trouver([uint32]$p.Id, "FLAPFLAP") }
        if ($hwnd -eq [IntPtr]::Zero) { throw "fenêtre introuvable" }
        Start-Sleep -Seconds 3   # initialisation (ports listés) puis assistant
        Envoyer $hwnd @(0x09, 0x09, 0x09, 0x09, 0x0D)
        for ($i = 0; $i -lt 40 -and -not $p.HasExited; $i++) { Start-Sleep -Milliseconds 250 }
        Verifier "réel : processus fermé après la relance" $p.HasExited ""
        $nouveau = Get-CimInstance Win32_Process -Filter "Name = '$(Split-Path -Leaf $Exe)'" | Where-Object { $_.ProcessId -ne $p.Id -and $_.CommandLine -like "*--simulateur*" -and $_.CommandLine -like "*$temp*" }
        Verifier "réel : relancé avec --simulateur" ($null -ne $nouveau) $(if ($nouveau) { "arguments : " + ($nouveau.CommandLine -replace '^"[^"]*"\s*', '') } else { "aucun processus" })
        if (Test-Path (Join-Path $temp "preferences.json")) {
            $json = Get-Content -Raw -Encoding utf8 (Join-Path $temp "preferences.json") | ConvertFrom-Json
            Verifier "réel : assistant pas marqué « fait »" ($json.general.assistant_fait -ne $true) "assistant_fait $($json.general.assistant_fait)"
        }
    }
    finally {
        if (-not $p.HasExited) { Stop-Process -Id $p.Id -Force }
        foreach ($n in @($nouveau)) { if ($n) { Stop-Process -Id $n.ProcessId -Force -ErrorAction SilentlyContinue } }
        Start-Sleep -Milliseconds 500
        Remove-Item -Recurse -Force $temp -ErrorAction SilentlyContinue
    }
}

Relancer

if ($echecs.Count) {
    Write-Host "`n$($echecs.Count) écart(s) :"
    $echecs | ForEach-Object { Write-Host "  $_" }
    exit 1
}
Write-Host "`nTout est conforme."
exit 0

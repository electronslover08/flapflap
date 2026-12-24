<#
verifier_accessibilite.ps1 - Ce qu'un lecteur d'écran (Narrateur, NVDA) reçoit
de l'application : arbre UI Automation de la vraie fenêtre WebView2, en mode
--simulateur avec un dossier temporaire de réglages.

    powershell -ExecutionPolicy Bypass -File outils\verifier_accessibilite.ps1
        [-Exe app\target\release\FlapFlap.exe]

Ne remplace pas une écoute au Narrateur (voix, verbosité, ordre de lecture en
mode balayage), mais vérifie ce qu'il lit : noms et rôles des contrôles,
ordre de tabulation (VRAIES frappes Tab : ne pas toucher clavier ni souris
pendant ~1 min), régions annoncées (LiveSetting : poli = status, assertif =
alert), dialogue de l'assistant. Code de sortie 0 si conforme.
#>
param([string]$Exe = "")

$ErrorActionPreference = "Stop"
if (-not $Exe) { $Exe = Join-Path $PSScriptRoot "..\app\target\release\FlapFlap.exe" }
$Exe = (Resolve-Path $Exe).Path
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class Clavier {
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern uint MapVirtualKey(uint code, uint type);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int dx, int dy, uint data, UIntPtr extra);
}
'@
$UIA = [System.Windows.Automation.AutomationElement]
# L'API gérée de .NET n'expose ni AriaRole ni LiveSetting : les rôles se lisent
# dans LocalizedControlType (langue de Windows ; Chromium : status -> « état »,
# alert -> « alerte », dialog -> « boîte de dialogue »)
$ROLE_ETAT = "^(état|status|Status|stato)$"
$ROLE_ALERTE = "^(alerte|alert|Warnung|avviso)$"
$ROLE_DIALOGUE = "dialog|Dialog|dialogo"
$echecs = New-Object System.Collections.Generic.List[string]

function Verifier([string]$nom, [bool]$ok, [string]$detail) {
    Write-Host ("{0,-52} {1}  {2}" -f $nom, $(if ($ok) { "ok" } else { "ÉCHEC" }), $detail)
    if (-not $ok) { $echecs.Add("$nom : $detail") }
}

function Get-Description($e) {
    if (-not $e) { return "(rien)" }
    $c = $e.Current
    return ("{0} « {1} »" -f $c.LocalizedControlType, $c.Name)
}

function Send-Touche([int]$vk, [switch]$Maj) {
    if ($Maj) { [Clavier]::keybd_event(0x10, [byte][Clavier]::MapVirtualKey(0x10, 0), 0, [UIntPtr]::Zero) }
    [Clavier]::keybd_event([byte]$vk, [byte][Clavier]::MapVirtualKey([uint32]$vk, 0), 0, [UIntPtr]::Zero)
    [Clavier]::keybd_event([byte]$vk, [byte][Clavier]::MapVirtualKey([uint32]$vk, 0), 2, [UIntPtr]::Zero)
    if ($Maj) { [Clavier]::keybd_event(0x10, [byte][Clavier]::MapVirtualKey(0x10, 0), 2, [UIntPtr]::Zero) }
    # UI Automation suit le focus avec retard (250 ms : élément vide lu, mesuré)
    Start-Sleep -Milliseconds 450
}

# Lance un scénario de capture ; renvoie @(processus, fenêtre UIA, dossier)
function Start-Scenario([string]$scenario) {
    $temp = Join-Path ([IO.Path]::GetTempPath()) ("flapflap-uia-" + [Guid]::NewGuid())
    New-Item -ItemType Directory -Force $temp | Out-Null
    $reglages = Join-Path $temp "reglages.json"
    [IO.File]::WriteAllText($reglages, "{ `"version`": 1, `"port`": `"COM-SIM`", `"liaison`": `"relecture`", `"theme`": `"light`" }")
    $p = Start-Process -FilePath $Exe -PassThru -ArgumentList @("--simulateur", "--reglages", "`"$reglages`"", "--capture", $scenario)
    $temoin = Join-Path $temp "capture-temoin.json"
    for ($i = 0; $i -lt 240; $i++) {
        Start-Sleep -Milliseconds 250
        try { if ((Get-Content -Raw -Encoding utf8 $temoin | ConvertFrom-Json).pret) { break } } catch {}
    }
    Start-Sleep -Milliseconds 800
    $cond = New-Object System.Windows.Automation.PropertyCondition($UIA::ProcessIdProperty, $p.Id)
    $fen = $UIA::RootElement.FindAll([System.Windows.Automation.TreeScope]::Children, $cond) | Where-Object { $_.Current.Name -like "FLAPFLAP*" } | Select-Object -First 1
    if (-not $fen) { throw "fenêtre introuvable ($scenario)" }
    # Chromium construit l'arbre d'accessibilité à la première demande d'un
    # client : interrogation de chauffe, puis attente (première lecture
    # incomplète, mesuré)
    [void]$fen.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
    Start-Sleep -Milliseconds 1500
    $h = [IntPtr]$fen.Current.NativeWindowHandle
    if ([Clavier]::GetForegroundWindow() -ne $h) {
        [Clavier]::mouse_event(0x0001, 0, 0, 0, [UIntPtr]::Zero)
        [void][Clavier]::SetForegroundWindow($h)
        Start-Sleep -Milliseconds 400
    }
    return @($p, $fen, $temp)
}

function Stop-Scenario($s) {
    if (-not $s[0].HasExited) { Stop-Process -Id $s[0].Id -Force }
    Start-Sleep -Milliseconds 300
    Remove-Item -Recurse -Force $s[2] -ErrorAction SilentlyContinue
}

function Get-Elements($fen, $type) {
    $c = New-Object System.Windows.Automation.PropertyCondition($UIA::ControlTypeProperty, $type)
    return $fen.FindAll([System.Windows.Automation.TreeScope]::Descendants, $c)
}

function Get-Annonces($fen) {
    $sortie = @()
    foreach ($e in $fen.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)) {
        $r = $e.Current.LocalizedControlType
        if ($r -match $ROLE_ETAT) { $sortie += , @(1, $e) } elseif ($r -match $ROLE_ALERTE) { $sortie += , @(2, $e) }
    }
    return $sortie
}

# ------------------------------------------------------------------ Affichage
Write-Host "=== Vue Affichage (connecté, composition faite)"
$s = Start-Scenario "affichage"
try {
    $sansNom = @()
    foreach ($t in @([System.Windows.Automation.ControlType]::Button, [System.Windows.Automation.ControlType]::ComboBox, [System.Windows.Automation.ControlType]::CheckBox, [System.Windows.Automation.ControlType]::RadioButton, [System.Windows.Automation.ControlType]::Edit)) {
        foreach ($e in (Get-Elements $s[1] $t)) { if (-not $e.Current.Name.Trim() -and -not $e.Current.IsOffscreen) { $sansNom += (Get-Description $e) } }
    }
    Verifier "contrôles visibles sans nom" ($sansNom.Count -eq 0) ($sansNom -join " ; ")
    $annonces = Get-Annonces $s[1]
    foreach ($a in $annonces) { Write-Host ("    région annoncée ({0}) : {1}" -f $(if ($a[0] -eq 1) { "polie" } else { "assertive" }), (Get-Description $a[1])) }
    Verifier "barre d'état : région polie (status)" (@($annonces | Where-Object { $_[0] -eq 1 }).Count -ge 1) ""
    Verifier "alertes : région assertive (alert)" (@($annonces | Where-Object { $_[0] -eq 2 }).Count -ge 1) ""
    Write-Host "    ordre de tabulation (ce que le Narrateur annonce à chaque Tab) :"
    $vus = @()
    for ($i = 1; $i -le 24; $i++) {
        Send-Touche 0x09
        $d = Get-Description ($UIA::FocusedElement)
        Write-Host ("      {0,2}. {1}" -f $i, $d)
        $vus += $d
    }
    $muets = @($vus | Where-Object { $_ -match "« »" })
    Verifier "Tab : chaque arrêt a un nom" ($muets.Count -eq 0) ($muets -join " ; ")
}
finally { Stop-Scenario $s }

# ------------------------------------------------------------------ Assistant
Write-Host "=== Assistant de démarrage"
$s = Start-Scenario "assistant-accueil"
try {
    $f = $UIA::FocusedElement
    Write-Host ("    focus à l'ouverture : " + (Get-Description $f))
    Verifier "focus à l'ouverture : titre de l'étape" ($f.Current.Name -eq "Bienvenue") (Get-Description $f)
    $dialogues = @($s[1].FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.LocalizedControlType -match $ROLE_DIALOGUE })
    foreach ($d in $dialogues) { Write-Host ("    dialogue : « {0} », description « {1} »" -f $d.Current.Name, $d.Current.HelpText) }
    Verifier "dialogue nommé" ($dialogues.Count -ge 1 -and $dialogues[0].Current.Name) ""
    Write-Host "    Tab dans le dialogue :"
    $sorti = $false
    for ($i = 1; $i -le 8; $i++) {
        Send-Touche 0x09
        $e = $UIA::FocusedElement
        Write-Host ("      {0,2}. {1}" -f $i, (Get-Description $e))
        # piège du dialogue modal : le focus ne doit jamais atteindre la page derrière
        if ($e.Current.Name -in @("Paramètres", "Connecter", "Envoyer au tableau")) { $sorti = $true }
    }
    Verifier "focus piégé dans le dialogue" (-not $sorti) ""
}
finally { Stop-Scenario $s }

# ------------------------------------------------------------------ Alerte
Write-Host "=== Alerte du tableau (mode TEST)"
$s = Start-Scenario "alerte"
try {
    # texte de la région : ses enfants (vue brute), relu jusqu'à 5 s
    $W = [System.Windows.Automation.TreeWalker]::RawViewWalker
    $texte = ""
    for ($k = 0; $k -lt 10 -and $texte -notmatch "TEST"; $k++) {
        $texte = ""
        foreach ($a in @(Get-Annonces $s[1] | Where-Object { $_[0] -eq 2 })) {
            $texte += " " + $a[1].Current.Name
            $c = $W.GetFirstChild($a[1])
            while ($c) { $texte += " " + $c.Current.Name; $c = $W.GetNextSibling($c) }
        }
        if ($texte -notmatch "TEST") { Start-Sleep -Milliseconds 500 }
    }
    Write-Host "    région assertive : « $($texte.Trim()) »"
    Verifier "alerte présente dans la région assertive" ($texte -match "TEST") ""
    $action = @(Get-Elements $s[1] ([System.Windows.Automation.ControlType]::Button) | Where-Object { $_.Current.Name -eq "Voir l'aide" })
    Verifier "bouton « Voir l'aide » atteignable (nommé)" ($action.Count -eq 1) ""
}
finally { Stop-Scenario $s }

if ($echecs.Count) {
    Write-Host "`n$($echecs.Count) écart(s) :"
    $echecs | ForEach-Object { Write-Host "  $_" }
    exit 1
}
Write-Host "`nTout est conforme."
exit 0

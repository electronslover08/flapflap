<#
verifier_mise_a_jour.ps1 - Essai complet d'une mise à jour, sans toucher à
l'application installée ni à GitHub : une copie d'essai (autre nom, autre
identifiant, autre clé, serveur local) s'installe, cherche, refuse deux paquets
falsifiés, puis se met à jour et se rouvre. Tout est désinstallé à la fin.

    powershell -ExecutionPolicy Bypass -File outils\verifier_mise_a_jour.ps1 -Dossier <dossier>

Le dossier contient les deux installateurs d'essai et leur signature
(FLAPFLAP-ESSAI_0.6.9_x64-setup.exe, FLAPFLAP-ESSAI_0.7.0_x64-setup.exe, .sig),
construits avec une clé jetable :
    npm run tauri signer generate -- --ci -w essai.key
    npm run tauri build -- --debug --config 0.6.9.json     (puis 0.7.0.json)
    { "productName": "FLAPFLAP-ESSAI", "mainBinaryName": "FlapFlapEssai",
      "identifier": "ch.nathanael.flapflap.essai", "version": "0.6.9",
      "bundle": { "createUpdaterArtifacts": true },
      "plugins": { "updater": { "pubkey": "<essai.key.pub>",
        "endpoints": ["http://127.0.0.1:8765/latest.json"],
        "dangerousInsecureTransportProtocol": true } } }
Aucun port série n'est ouvert (port enregistré inexistant).
#>
param([Parameter(Mandatory = $true)][string]$Dossier, [string]$Ancienne = "0.6.9", [string]$Nouvelle = "0.7.0")

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$UIA = [System.Windows.Automation.AutomationElement]
$Descendants = [System.Windows.Automation.TreeScope]::Descendants
$Dossier = (Resolve-Path $Dossier).Path
$Installee = Join-Path $env:LOCALAPPDATA "FLAPFLAP-ESSAI"
$Exe = Join-Path $Installee "FlapFlapEssai.exe"
$Donnees = Join-Path $env:LOCALAPPDATA "ch.nathanael.flapflap.essai"
# clé de registre de l'installateur (éditeur\produit)
$Registre = "HKCU:\Software\Nathanaël\FLAPFLAP-ESSAI"
$echecs = New-Object System.Collections.Generic.List[string]
if (Test-Path $Installee) { throw "$Installee existe déjà : à examiner avant l'essai." }

function Verifier([string]$nom, [bool]$ok, [string]$detail = "") {
    Write-Host ("{0,-62} {1}  {2}" -f $nom, $(if ($ok) { "ok" } else { "ÉCHEC" }), $detail)
    if (-not $ok) { $echecs.Add($nom) }
}
function Get-Requetes([string]$quoi) { @(Get-Content $trace -ErrorAction SilentlyContinue | Where-Object { $_ -match "GET /$quoi" }).Count }
function Get-Version { (Get-Item $Exe).VersionInfo.ProductVersion }

# Annonce servie : version annoncée, installateur, signature
function Set-Annonce([string]$version, [string]$fichier, [string]$signature) {
    Copy-Item $fichier (Join-Path $www "paquet.exe") -Force
    $a = @{ version = $version; notes = "Essai de mise à jour."; platforms = @{ "windows-x86_64" = @{ signature = $signature; url = "http://127.0.0.1:8765/paquet.exe" } } }
    [IO.File]::WriteAllText((Join-Path $www "latest.json"), ($a | ConvertTo-Json -Depth 5))
}
function Get-Fenetre([int]$delai = 20) {
    for ($i = 0; $i -lt $delai * 4; $i++) {
        $p = Get-Process FlapFlapEssai -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($p) {
            $c = New-Object System.Windows.Automation.PropertyCondition($UIA::ProcessIdProperty, $p.Id)
            $f = $UIA::RootElement.FindAll([System.Windows.Automation.TreeScope]::Children, $c) | Where-Object { $_.Current.Name -like "FLAPFLAP*" } | Select-Object -First 1
            if ($f) { return $f }
        }
        Start-Sleep -Milliseconds 250
    }
    throw "fenêtre d'essai introuvable"
}
# Attend un texte (motif) ou un bouton dans la fenêtre ; $null après le délai
function Wait-Element([string]$motif, [string]$type = "", [int]$delai = 15) {
    for ($i = 0; $i -lt $delai * 4; $i++) {
        try {
            $f = Get-Fenetre 2
            $e = $f.FindAll($Descendants, [System.Windows.Automation.Condition]::TrueCondition) | Where-Object {
                $_.Current.Name -match $motif -and (-not $type -or $_.Current.ControlType.ProgrammaticName -eq "ControlType.$type") } | Select-Object -First 1
            if ($e) { return $e }
        } catch [System.Windows.Automation.ElementNotAvailableException] { }
        Start-Sleep -Milliseconds 250
    }
    return $null
}
function Invoke-Bouton([string]$motif) {
    $b = Wait-Element $motif "Button"
    if (-not $b) { throw "bouton introuvable : $motif" }
    $b.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}
function Start-Essai { Start-Process $Exe -ArgumentList @("--reglages", "`"$reglages`"") }
function Stop-Essai {
    $p = Get-Process FlapFlapEssai -ErrorAction SilentlyContinue
    if ($p) { [void]$p.CloseMainWindow(); [void]$p.WaitForExit(8000) }
}

$temp = Join-Path ([IO.Path]::GetTempPath()) ("flapflap-maj-" + [Guid]::NewGuid())
$www = Join-Path $temp "www"
New-Item -ItemType Directory -Force $www | Out-Null
$trace = Join-Path $temp "serveur.txt"
$reglages = Join-Path $temp "reglages.json"
[IO.File]::WriteAllText($reglages, '{ "version": 1, "port": "COM250", "liaison": "relecture", "theme": "light" }')
$anc = Join-Path $Dossier "FLAPFLAP-ESSAI_${Ancienne}_x64-setup.exe"
$nouv = Join-Path $Dossier "FLAPFLAP-ESSAI_${Nouvelle}_x64-setup.exe"
$sigAnc = (Get-Content -Raw "$anc.sig").Trim(); $sigNouv = (Get-Content -Raw "$nouv.sig").Trim()
$python = (Get-Command python).Source
$serveur = Start-Process $python -ArgumentList @("-u", "-m", "http.server", "8765", "--bind", "127.0.0.1", "--directory", "`"$www`"") -RedirectStandardError $trace -RedirectStandardOutput "$trace.out" -WindowStyle Hidden -PassThru
try {
    Start-Process $anc -ArgumentList "/S" -Wait
    # Une installation normale mémorise la langue choisie ; en silencieux (/S),
    # non : la mise à jour redemanderait la langue et attendrait un clic.
    Set-ItemProperty $Registre "Installer Language" "1036"
    Verifier "copie d'essai installée" ((Test-Path $Exe) -and (Get-Version) -eq $Ancienne) (Get-Version)

    # 1. paquet qui ne correspond pas à sa signature
    Set-Annonce $Nouvelle $nouv $sigAnc
    Start-Essai
    Verifier "question posée avant toute requête" ($null -ne (Wait-Element "^Chercher les nouvelles versions"))
    Start-Sleep -Seconds 1
    Verifier "aucune requête avant la réponse" ((Get-Requetes "latest.json") -eq 0)
    Invoke-Bouton "^Oui, chercher$"
    Verifier "nouvelle version proposée" ($null -ne (Wait-Element "FlapFlap $([regex]::Escape($Nouvelle)) est disponible"))
    Invoke-Bouton "^Installer$"
    Verifier "paquet mal signé refusé" ($null -ne (Wait-Element "n'est pas signé par FlapFlap"))
    Verifier "rien d'installé" ((Get-Version) -eq $Ancienne) (Get-Version)
    Stop-Essai

    # 2. ancien paquet, bien signé, annoncé comme une version plus récente
    Set-Annonce "0.9.9" $nouv $sigNouv
    Start-Essai
    Verifier "au 2e démarrage, recherche sans question" ($null -ne (Wait-Element "FlapFlap 0\.9\.9 est disponible"))
    Invoke-Bouton "^Installer$"
    Verifier "version annoncée différente de la version signée : refusée" ($null -ne (Wait-Element "n'est pas signé par FlapFlap"))
    Verifier "rien d'installé" ((Get-Version) -eq $Ancienne) (Get-Version)
    Stop-Essai

    # 3. vraie mise à jour
    Set-Annonce $Nouvelle $nouv $sigNouv
    Start-Essai
    [void](Wait-Element "FlapFlap $([regex]::Escape($Nouvelle)) est disponible")
    $avant = (Get-Process FlapFlapEssai | Select-Object -First 1).Id
    $debut = Get-Date
    Invoke-Bouton "^Installer$"
    for ($i = 0; $i -lt 160; $i++) {
        $p = Get-Process FlapFlapEssai -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($p -and $p.Id -ne $avant) { break }
        Start-Sleep -Milliseconds 250
    }
    Verifier "application rouverte toute seule" ($p -and $p.Id -ne $avant) ("{0:n0} s" -f ((Get-Date) - $debut).TotalSeconds)
    Verifier "nouvelle version installée" ((Get-Version) -eq $Nouvelle) (Get-Version)
    [void](Get-Fenetre)
    $ligne = (Get-CimInstance Win32_Process -Filter "Name='FlapFlapEssai.exe'" | Select-Object -First 1).CommandLine
    Verifier "mêmes arguments après la mise à jour" ($ligne -like "*--reglages*reglages.json*") $ligne
    $n = Get-Requetes "latest.json"
    Start-Sleep -Seconds 3
    Verifier "recherche au redémarrage, à jour : aucun bandeau" ((Get-Requetes "latest.json") -ge 3 -and -not (Wait-Element "est disponible" "" 2)) "$n requêtes"
    $r = Get-Content -Raw -Encoding utf8 $reglages | ConvertFrom-Json
    Verifier "réglages gardés" ($r.port -eq "COM250" -and $r.liaison -eq "relecture") "$($r.port), $($r.liaison)"
    Stop-Essai
} finally {
    Get-Process FlapFlapEssai, "FLAPFLAP-ESSAI-*-installer" -ErrorAction SilentlyContinue | Stop-Process -Force
    if (-not $serveur.HasExited) { Stop-Process -Id $serveur.Id -Force }
    $desinstaller = Join-Path $Installee "uninstall.exe"
    if (Test-Path $desinstaller) { Start-Process $desinstaller -ArgumentList "/S" -Wait; Start-Sleep -Seconds 3 }
    if (Test-Path $Registre) { Remove-Item -Recurse $Registre }
    if (Test-Path $Donnees) { Remove-Item -Recurse -Force $Donnees }
    Write-Host "traces : $temp"
}
Verifier "copie d'essai désinstallée" (-not (Test-Path $Exe))
if ($echecs.Count) { Write-Host "$($echecs.Count) échec(s) : $($echecs -join ' ; ')"; exit 1 }
Write-Host "Mise à jour conforme."

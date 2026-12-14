# Extrait de CHANGELOG.md la section d'une version ("## [0.4.0] ...") vers un fichier.
param([Parameter(Mandatory)][string]$Tag, [string]$Out = "notes.md")
$version = $Tag.TrimStart("v")
$lines = Get-Content CHANGELOG.md -Encoding utf8
$heading = "^## \[$([regex]::Escape($version))\]"
$start = -1
for ($i = 0; $i -lt $lines.Count; $i++) {
    if ($lines[$i] -match $heading) { $start = $i; break }
}
if ($start -lt 0) { throw "CHANGELOG.md : pas de section '## [$version]'" }
$end = $lines.Count
for ($i = $start + 1; $i -lt $lines.Count; $i++) {
    if ($lines[$i] -match '^## ') { $end = $i; break }
}
$body = ($lines[($start + 1)..($end - 1)] -join "`n").Trim()
if (-not $body) { throw "CHANGELOG.md : la section $version est vide" }
Set-Content -Path $Out -Value $body -Encoding utf8

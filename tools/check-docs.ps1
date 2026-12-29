#requires -Version 7.2
[CmdletBinding()]
param([ValidateSet('docs:check', 'docs:check:strict')][string]$Mode = 'docs:check')

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$docs = Join-Path $root 'docs'
$index = 'docs/README.md'
$files = @('README.md', 'README.zh-CN.md', 'AGENTS.md', $index, 'docs/00-doc-rules.md', 'docs/assets/README.md', 'resources/web/VENDOR.md')
$files += Get-ChildItem -LiteralPath $docs -File -Filter '*.zh-CN.md' | ForEach-Object { "docs/$($_.Name)" }

# Preserve upstream translations and historical release notes as source material.
foreach ($directory in Get-ChildItem -LiteralPath $docs -Directory) {
    if ($directory.Name -notmatch '^\d{2}-') { continue }
    foreach ($file in Get-ChildItem -LiteralPath $directory.FullName -File -Filter '*.md' -Recurse) {
        $files += [IO.Path]::GetRelativePath($root, $file.FullName).Replace('\', '/')
    }
}

$issues = [Collections.Generic.List[string]]::new()
$numbers = '一', '二', '三', '四', '五', '六', '七', '八', '九', '十', '十一', '十二',
    '十三', '十四', '十五', '十六', '十七', '十八', '十九', '二十'
$links = 0
$pages = @{}
foreach ($name in $files) {
    $file = Join-Path $root $name
    $pages[$name] = [Collections.Generic.List[string]]::new()
    if (![IO.File]::Exists($file)) {
        $issues.Add("[$name] Missing file")
        continue
    }
    $source = [IO.File]::ReadAllText($file)
    $text = [regex]::Replace($source, '(?ms)^[ \t]*(\x60{3,}|~{3,})[^\r\n]*\r?\n.*?^[ \t]*\1[ \t]*\r?$', '')
    $text = [regex]::Replace($text, '\x60[^\x60\r\n]*\x60', '')
    foreach ($match in [regex]::Matches($text, '\[[^\]\r\n]*\]\([ \t]*(?<href><[^>\r\n]+>|(?:[^()\s]|\([^()\s]*\))+)(?:[ \t]+"[^"\r\n]*")?[ \t]*\)')) {
        $href = $match.Groups['href'].Value.Trim('<', '>')
        if ($href -match '^(https?://|mailto:|#)') { continue }
        $links++
        $target = [Uri]::UnescapeDataString(($href -split '[#?]')[0]).Replace('\', '/')
        $full = [IO.Path]::GetFullPath($target, (Split-Path -Parent $file))
        $relative = [IO.Path]::GetRelativePath($root, $full).Replace('\', '/')
        if ($target -match '^(/|[a-z]:)' -or $relative -match '^\.\.(/|$)' -or !(Test-Path -LiteralPath $full)) {
            $issues.Add("[$name] Invalid local link $href")
        } elseif ($relative -like 'docs/*.md') {
            $pages[$name].Add($relative)
        }
    }
    if ($Mode -ne 'docs:check:strict') { continue }
    if ([regex]::Matches($text, '(?m)^# ').Count -ne 1) { $issues.Add("[$name] Expected one title") }
    if ($text -notmatch '(?m)^# .*?[\u4e00-\u9fff]') { $issues.Add("[$name] Expected a Chinese title") }
    if ($name.StartsWith('docs/')) {
        # The in-app client guide renderer displays quote markers as text.
        $marker = if ($name -eq 'docs/self-signed-client.zh-CN.md') { '' } else { '> ' }
        if ($text -cnotmatch "(?m)^${marker}\*\*状态\*\*[ \t]*[—:：-]?[ \t]*(DRAFT|CURRENT|SUPERSEDED|ARCHIVED)\b") {
            $issues.Add("[$name] Missing or invalid 状态")
        }
        foreach ($field in '维护提示', '最后验证') {
            if (!$text.Contains("${marker}**$field**")) { $issues.Add("[$name] Missing $field") }
        }
    }
    $section = $subsection = 0
    foreach ($heading in [regex]::Matches($text, '(?m)^#{2,3} .+')) {
        if ($heading.Value.StartsWith('## ')) {
            $prefix = "## $($numbers[$section])、"
            $section++
            $subsection = 0
        } else {
            $subsection++
            $prefix = "### $subsection、"
        }
        if (!$section -or !$heading.Value.StartsWith($prefix)) { $issues.Add("[$name] Expected $prefix") }
        elseif ($heading.Value.Substring($prefix.Length) -notmatch '[\u4e00-\u9fff]') { $issues.Add("[$name] Expected a Chinese section name after $prefix") }
    }
    if (!$section) { $issues.Add("[$name] Expected numbered sections") }
}

if ($Mode -eq 'docs:check:strict') {
    # Follow chapter indexes such as 07-inspired/00-overview.md, including nested archives.
    $queue = [Collections.Generic.Queue[string]]::new()
    $seen = [Collections.Generic.HashSet[string]]::new()
    $queue.Enqueue($index)
    while ($queue.Count) {
        $page = $queue.Dequeue()
        if (!$seen.Add($page)) { continue }
        foreach ($child in $pages[$page]) { $queue.Enqueue($child) }
    }
    foreach ($name in $files) {
        if ($name.StartsWith('docs/') -and !$seen.Contains($name)) { $issues.Add("[$name] Unreachable from $index") }
    }
}
if ($issues.Count) { throw (($issues | Select-Object -Unique) -join [Environment]::NewLine) }
Write-Output "$Mode passed for $($files.Count) files and $links local links."

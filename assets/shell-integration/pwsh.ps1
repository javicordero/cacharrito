# Cacharrito shell integration for PowerShell (pwsh).
#
# Emits OSC 7 (current directory), OSC 0 (tab title) and OSC 133 prompt marks
# (D at the start of the next prompt, A at the start of the returned prompt
# and B at its end) so Cacharrito can inherit the cwd, label tabs and annotate
# commands. It wraps the existing prompt function, calls it and only prepends/
# appends escape sequences to its output; it never edits your $PROFILE.
#
# Enable it from $PROFILE (one line, optional):
#   if (Test-Path "$HOME/.local/share/cacharrito/shell-integration/pwsh.ps1") { . "$HOME/.local/share/cacharrito/shell-integration/pwsh.ps1" }
# System-wide installs live in /usr/share/cacharrito/shell-integration/; adjust
# the path there. Disable it by removing that line.
#
# OSC 133 C (command output start) is deliberately not emitted: PowerShell has
# no safe, simple pre-execution hook for it. Emulating C would mean replacing
# PSReadLine key handlers, which this snippet never does.
#
# Predictive suggestions are opt-in and only switch on inside Cacharrito
# ($env:TERM_PROGRAM -eq 'cacharrito'): HistoryAndPlugin with InlineView when
# the installed PSReadLine supports predictor plugins, plain History otherwise.
# RightArrow accepts a whole suggestion and Ctrl+f the next word (PSReadLine
# defaults, left untouched); F2 toggles between InlineView and ListView.

if (-not $global:__CacharritoPwshIntegration) {
    $global:__CacharritoPwshIntegration = $true
    $global:__CacharritoPromptSeen = $false

    # Preserve the user's existing prompt function, if any. Its script block is
    # kept verbatim and invoked (below) on every prompt, so themes and custom
    # prompts keep working exactly as before.
    $previousPrompt = Get-Item -Path 'Function:\prompt' -ErrorAction SilentlyContinue
    if ($null -ne $previousPrompt) {
        $global:__CacharritoPreviousPrompt = $previousPrompt.ScriptBlock
    } else {
        $global:__CacharritoPreviousPrompt = $null
    }

    function script:__Cacharrito-Osc7 {
        $directory = (Get-Location).Path
        $hostName = $env:HOSTNAME
        if (-not $hostName) {
            try {
                $hostName = ([System.Net.Dns]::GetHostName() -split '\.')[0]
            } catch {
                $hostName = 'localhost'
            }
        }
        # Escape each path segment, keep the slashes (and a leading slash).
        $escaped = (($directory -replace '\\', '/') -split '/' | ForEach-Object {
            [System.Uri]::EscapeDataString($_)
        }) -join '/'
        if ($directory -match '^[a-z]:[\\/]') {
            $escaped = '/' + $escaped
        }
        $esc = [char]27
        "$esc]7;file://$hostName$escaped$esc\"
    }

    function script:__Cacharrito-DirectoryTitle {
        $directory = (Get-Location).Path
        if ($directory -eq $HOME) {
            $title = '~'
        } else {
            $title = Split-Path -Leaf $directory
            if (-not $title) {
                $title = $directory
            }
        }
        # Strip ASCII control characters so a folder name cannot break OSC.
        return ($title -replace '[\x00-\x1F\x7F]', '')
    }

    function global:prompt {
        # Capture the previous command's status before anything else runs:
        # calling the saved prompt (or our own helpers) would overwrite $? and
        # may overwrite $LASTEXITCODE. $? itself is a read-only automatic
        # variable and cannot be reassigned, so it is only read here for the
        # D mark; $LASTEXITCODE is restored after the saved prompt runs.
        $lastSuccess = $?
        $lastExitCode = $LASTEXITCODE
        if ($lastSuccess) {
            $exitCode = 0
        } elseif ($null -ne $lastExitCode) {
            $exitCode = $lastExitCode
        } else {
            $exitCode = 1
        }

        $esc = [char]27
        $st = "$esc\"

        # D closes the previous command (not on the very first prompt), A
        # opens this prompt, then OSC 7 / OSC 0 refresh cwd and title.
        $prefix = ''
        if ($global:__CacharritoPromptSeen) {
            $prefix += "$esc]133;D;$exitCode$st"
        }
        $global:__CacharritoPromptSeen = $true
        $prefix += "$esc]133;A$st"
        $prefix += __Cacharrito-Osc7
        $title = __Cacharrito-DirectoryTitle
        $prefix += "$esc]0;$title$st"

        # Call the preserved prompt and keep its returned text untouched.
        # (A prompt that writes via Write-Host still displays as before.)
        if ($null -ne $global:__CacharritoPreviousPrompt) {
            $previousOutput = & $global:__CacharritoPreviousPrompt
            $previousText = (@($previousOutput) | ForEach-Object { [string]$_ }) -join ''
        } else {
            $previousText = "PS $((Get-Location).Path)> "
        }
        if ($null -ne $lastExitCode) {
            $global:LASTEXITCODE = $lastExitCode
        }

        # B marks the end of the prompt / start of command input.
        return "$prefix$previousText$esc]133;B$st"
    }

    # Predictive IntelliSense, only inside Cacharrito. No PSReadLine key
    # handlers are touched: RightArrow/Ctrl+f acceptance stays the default.
    # F2 switches between InlineView (ghost text) and ListView if wanted.
    if ($env:TERM_PROGRAM -eq 'cacharrito' -and -not $global:__CacharritoPrediction) {
        $global:__CacharritoPrediction = $true
        try {
            Set-PSReadLineOption -PredictionSource HistoryAndPlugin -PredictionViewStyle InlineView -ErrorAction Stop
        } catch {
            try {
                Set-PSReadLineOption -PredictionSource History -ErrorAction Stop
            } catch {
                # PSReadLine unavailable or too old: leave its defaults alone.
            }
        }
    }
}

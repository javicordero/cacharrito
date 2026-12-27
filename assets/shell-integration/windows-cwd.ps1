# Embedded in interactive Windows PowerShell and pwsh launches. Keep the
# full opt-in integration, profile and PSReadLine settings independent.
if (-not $global:__CacharritoPwshIntegration -and -not $global:__CacharritoCwdPrompt) {
    $global:__CacharritoCwdPrompt = $function:prompt
    function global:prompt {
        $previous = & $global:__CacharritoCwdPrompt
        $location = $ExecutionContext.SessionState.Path.CurrentLocation
        if ($location.Provider.Name -eq 'FileSystem' -and $location.ProviderPath -match '^[a-z]:\\') {
            [Console]::Write(('{0}]9;9;{1}{2}' -f [char]27, $location.ProviderPath, [char]7))
        }
        $previous
    }
}

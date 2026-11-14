$global:V7NativePrompt = $function:prompt
function global:prompt {
    $v7Result = & $global:V7NativePrompt
    if ($PWD.Provider.Name -eq 'FileSystem') {
        try { [Environment]::CurrentDirectory = $PWD.ProviderPath } catch { }
    }
    $v7Result
}

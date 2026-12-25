# Shell integration of NEXORA for PowerShell. Joined on one line and given
# with -Command: single quotes only, a semicolon after each statement.
$Global:__nx = @{ prompt = $function:prompt; read = $null; id = -1; e = [string][char]27; b = [string][char]7 };
function Global:__nx_mark($text) { $Global:__nx.e + ']' + $text + $Global:__nx.b };
function Global:prompt {
  $ok = $?; $code = $Global:LASTEXITCODE; $out = '';
  $last = Get-History -Count 1; $id = 0; if ($last) { $id = $last.Id };
  if ($Global:__nx.id -ge 0) {
    if ($id -ne $Global:__nx.id) { $n = 0; if (-not $ok) { $n = 1; if ($code) { $n = $code } }; $out += __nx_mark('133;D;' + $n) }
    else { $out += __nx_mark('133;D') }
  };
  $Global:__nx.id = $id;
  $out += __nx_mark('133;A');
  if ($pwd.Provider.Name -eq 'FileSystem') { $out += __nx_mark('633;P;Cwd=' + $pwd.ProviderPath) };
  if (-not $ok) { Write-Error 'x' -ErrorAction Ignore };
  $text = & $Global:__nx.prompt;
  $Global:LASTEXITCODE = $code;
  $out + $text + (__nx_mark('133;B'))
};
if ($function:PSConsoleHostReadLine) {
  $Global:__nx.read = $function:PSConsoleHostReadLine;
  function Global:PSConsoleHostReadLine { $line = & $Global:__nx.read; [Console]::Write((__nx_mark('133;C'))); $line }
};

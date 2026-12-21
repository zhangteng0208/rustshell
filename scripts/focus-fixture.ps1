[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$ReadyFile,
    [Parameter(Mandatory)][string]$StopFile
)

# A short-lived, ordinary WinForms window used only as a focus target by
# smoke-focus-reporting.ps1. It has no document or user state.
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
$form = [Windows.Forms.Form]::new()
$form.Text = 'RustShell Focus Fixture'
$form.StartPosition = [Windows.Forms.FormStartPosition]::Manual
$form.Location = [Drawing.Point]::new(140, 140)
$form.ClientSize = [Drawing.Size]::new(480, 230)
$form.BackColor = [Drawing.Color]::FromArgb(18, 18, 22)
$form.ForeColor = [Drawing.Color]::FromArgb(240, 240, 250)
$form.Font = [Drawing.Font]::new('Segoe UI', 14)
$label = [Windows.Forms.Label]::new()
$label.Dock = [Windows.Forms.DockStyle]::Fill
$label.TextAlign = [Drawing.ContentAlignment]::MiddleCenter
$label.Text = 'RustShell focus fixture'
$form.Controls.Add($label)
$timer = [Windows.Forms.Timer]::new()
$timer.Interval = 80
$timer.Add_Tick({
    if (Test-Path -LiteralPath $StopFile) {
        $timer.Stop()
        $form.Close()
    }
})
$form.Add_Shown({
    $form.Activate()
    [IO.File]::WriteAllText($ReadyFile, $form.Handle.ToInt64().ToString())
})
$timer.Start()
try {
    [void]$form.ShowDialog()
} finally {
    $timer.Dispose()
    $form.Dispose()
}

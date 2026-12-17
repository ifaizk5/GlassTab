# GlassTab privacy policy

GlassTab has no accounts, no analytics and no server of its own. Its author receives no data from it.

## What GlassTab connects to

- **The websites you open in the overlay.** They load in Microsoft Edge WebView2 and can set cookies and keep you signed in, as in any browser. Each site's own privacy policy applies. Unless you pick another site, GlassTab opens YouTube Shorts when it starts.
- **GitHub, to check for updates.** GlassTab asks GitHub for the latest release when it starts and once a day. The request contains the GlassTab version; like any web request, it also shows GitHub your IP address. Turn this off in Settings > Check for updates. An update is downloaded only when you choose "Install update". GitHub's privacy statement applies: https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement
- **Microsoft, through WebView2.** WebView2 is a Microsoft component and may send diagnostic data to Microsoft under Microsoft's privacy statement: https://privacy.microsoft.com/privacystatement

## Crash reports

A crash report is written to your PC. The next time GlassTab starts, it offers to open a GitHub issue with the report filled in. Nothing is published unless you submit that issue yourself.

## What setup changes on your PC

- Installs GlassTab for your Windows user only, with a Start menu shortcut.
- Downloads and installs Microsoft Edge WebView2 from Microsoft if your PC does not have it.
- GlassTab starts with Windows only if you turn that on.

## What is stored on your PC, and how to remove it

- Settings: %APPDATA%\GlassTab
- Website sign-ins, log and crash report: %LOCALAPPDATA%\GlassTab

Uninstall GlassTab from Windows Settings > Apps. The uninstaller asks whether to delete these folders too.

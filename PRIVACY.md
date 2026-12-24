# Muusy Island privacy policy

This policy covers the Rust Windows app and the optional Muusy browser extensions maintained by [Marvin2026B](https://github.com/Marvin2026B). There is no Muusy account, analytics service or remote Muusy backend.

## What stays on the PC

The app reads Windows media sessions, local application names, shortcuts, icons and supported device battery information to display playback, the dock and battery status. It reads audio levels for visualization. Preferences, hotkeys and selected application paths are stored in the user's local Muusy Island 2 settings folder. Existing settings may be imported from the original application.

The optional extension reads YouTube Music page information such as the current URL, title, artist, artwork link, playback state and queue. It exchanges this information and playback commands with the desktop app over local HTTP and WebSocket on 127.0.0.1 port 8765. Other local programs can potentially access that endpoint. Do not expose it to the network. The browser stores command progress, tab state and limited diagnostics locally for recovery and troubleshooting.

## External connections

- When the YouTube Music integration is used, the app requests cover artwork from Google and YouTube image hosts. Those requests expose the requested image URL and connection information, including IP address, to Google. [Google privacy policy](https://policies.google.com/privacy)
- If Discord Rich Presence is enabled, playback details such as title, artist, source and timing are sent to the local Discord client and may be visible to others according to your Discord settings. Disable presence in the app to stop sharing. [Discord privacy policy](https://discord.com/privacy)
- The websites, browsers, app stores and other applications you choose to use have their own policies. [Microsoft privacy statement](https://privacy.microsoft.com/privacystatement) · [GitHub privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement)

## Control and removal

Disable integrations in settings and remove browser extensions in your browser. The desktop installer preserves settings after uninstall. To remove preferences, close the app and delete its settings.json from the Muusy Island 2 folder under LocalAppData. If imported, the original settings file remains separate. Remove the extension's local data through your browser. Do not post personal settings, account details or listening history in public issues.

For privacy questions contact the maintainer via the [project](https://github.com/Marvin2026B/Muusy-Island). Use [private reporting](https://github.com/Marvin2026B/Muusy-Island/security/policy) for security issues.

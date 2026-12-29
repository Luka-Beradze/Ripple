# Ripple Login 0.9.0

A separate, experimental Windows x64 edition for Signal accounts created without a phone number. It keeps the Rust desktop interface and uses signal-cli 0.14.11 for the Signal connection. It does not change your original Ripple installation, your phone number or your Signal account settings.

## Conversations and appearance

Choose **+ New** and enter a full Signal username such as alex.42 or a phone number with a country code. Open chat checks Signal for that exact address. Opening a chat sends no message. Ripple remembers added contacts locally with your encrypted nicknames. Phone number discovery depends on the other person's Signal settings.

Use **Ctrl+F** to filter conversations by name, nickname, ID or loaded message text. Search runs locally and skips disappearing messages. Enter opens the first visible result. Escape clears the filter.

Go to **Settings → Appearance** to pick Night, Day, Forest or Plum, change individual colors or reset defaults. Zoom ranges from 80% to 150% and adapts to available window space. Use Ctrl+plus, Ctrl+minus or Ctrl+0. Appearance preferences are saved on this PC.

## Local history and Windows icon

Ripple restores conversations automatically after connecting to the same Signal account. It saves confirmed outgoing and incoming messages from version 0.9 onward within the existing 200-message window per chat, with up to 12 recent thumbnails per conversation. Saving an original still depends on the backend attachment cache. Disappearing messages, view-once content, unconfirmed sends, drafts and demo chats are excluded. Deleting a message updates the local history.

History files in %LOCALAPPDATA%\RippleLogin\history-v1 use Windows DPAPI under the current Windows user and are separated by Signal account. They remain on disk after unlinking. Close Ripple before removing this folder if you want to erase all saved Ripple history on this PC. Only one Ripple instance can write an account's history at a time. A history warning in the sidebar means changes may not be saved. Files that cannot be decrypted are left untouched.

The Ripple icon is built into the Windows executable and window. If an older pinned shortcut still points to the previous executable, pin the new version.

## Upgrade from 0.3 through 0.8

Close the previous window. Run Ripple-0.9.0.exe directly or extract the ZIP and run ripple-login.exe and choose Connect Signal Login. Both releases use the same account and runtime folder. Leave that folder in place. Old sessions did not save a chat history, so closing the old app clears its visible messages. If a QR appears unexpectedly, check your linked devices before creating another link.

## Right-click a message

- **Delete from Ripple** removes a bubble from this window only. Other devices and files remain unchanged.
- **Delete for everyone** appears on your own confirmed messages sent within 24 hours. Confirm to request deletion through Signal. Removal is best effort. Recipients may retain copies or quotes.
- **Save as** appears for each available image or video. Pick a new filename. Existing files are never overwritten. View-once media is excluded.

The backend now automatically downloads incoming attachments into its local account storage, which can consume bandwidth and disk space. Save as creates a separate copy. Local deletion and message expiration do not clean up cached files or saved copies. Older versions skipped incoming attachments, so earlier files may need to be sent again.

## Composer and disappearing messages

The icons to the right of the text field are 🖼 for images, 🎞 for Tenor, 😀 for emoji and ➤ to send. Press Ctrl+V or Shift+Insert in a conversation to attach a screenshot, a copied picture file, GIF data or a direct media.tenor.com GIF URL. A pasted image stays in the draft until you send it. Some browsers copy only a still frame. Copy the original GIF file from Explorer to preserve animation.

Click Timer beside Settings for the current conversation. Choose Off or one of the presets from 5 seconds to 4 weeks. The live client asks signal-cli to change the conversation expiration, which can affect other participants. Unknown means no duration has been reported. Check your phone if unsure. Offline demo changes stay local.

New messages with a known timer disappear from the local view. Outgoing timers start on confirmation or receipt of a phone sync. Incoming timers start when the conversation is selected in the foreground. Timers are independent of later changes. Ripple does not coordinate read times across devices or guarantee deletion of every backend copy. Live timer interoperability and clipboard behavior in other apps remain unverified.

## Controls

- Image opens a file picker for PNG, JPEG, WebP and GIF. Choose one file up to 16 MiB. The filename appears above the message field. Add a caption if desired, then click Send. Click × to remove it. The original file contents including any embedded metadata are sent. New sent and received JPEG, PNG and GIF messages show inline thumbnails up to 320 × 224. GIFs show one frame. WebP support depends on the Windows decoder. Videos and unsupported formats still use Save as. Only the first eight supported images per message are requested. View-once content stays hidden.
- Tenor opens the Tenor website after confirmation. Save a GIF and use Image to attach it. Alternatively paste a direct https://media.tenor.com/.../file.gif URL into the message field, then press Enter. A regular Tenor page link is different from the GIF address. The download happens on Send and goes directly to Tenor. Google discontinued third-party Tenor API access. There is no embedded search.
- Emoji opens a picker. Click an emoji to insert it or use Windows key + period. Dismiss the picker by clicking outside it.
- Choose a conversation and click Settings. Save a nickname for this computer or clear it and save to revert. Nicknames use Windows DPAPI and are scoped to this account. The offline demo keeps them in memory only.
- Request sync asks the primary phone to synchronize contacts and groups in the background without an approval notification. The contact list refreshes after about 12 seconds. This is not a history import. Secure Backup restoration is available during Signal setup on the phone. Never enter your recovery key into Ripple. For existing phone history, the official Signal Desktop offers Transfer Message History during linking. The two guides in Settings explain these separate workflows.

## Connect

1. Extract the archive and run ripple-login.exe. Choose Connect Signal Login. The offline demo does not download anything.
2. Allow time for the first connection. The program downloads Eclipse Temurin Java 25 (Windows x64 JRE) and signal-cli from their GitHub release pages. It checks the SHA-256 digests against GitHub release metadata before extracting. It uses Windows curl and tar and makes no system-wide Java or PATH changes.
3. On your phone, open Signal settings, choose Linked devices, tap the plus button and scan the new code from Ripple Login. Keep the QR private. Confirm the device name Ripple Login. No account recovery key is needed.
4. Try sending a short message to Note to Self. Confirm it appears on your phone before relying on the connection. On subsequent launches click Connect Signal Login again. The app selects the one account in its own folder by account ID.

## Troubleshooting

- Make sure the window title says Signal Login 0.9. The older Native build still requires a numbered account. A QR code from the old build cannot be reused.
- A download failure or rate limit happens before pairing. Check access to GitHub and retry. A checksum failure stops installation.
- For a timeout, reconnect and scan a fresh code. If a link may have succeeded, check Linked devices on your phone first. Keep only one Ripple Login window open.
- Share only the error text if reporting an issue. Never share the QR, account folder or recovery key.

## Scope and privacy

The first-run packages and account data live under %LOCALAPPDATA%\RippleLogin. The account directory is managed by signal-cli and contains sensitive local data. This edition does not use the previous prototype's SQLCipher database. Unlink on the phone to revoke future access. Unlinking does not erase local files. The app does not automatically update the bundled runtime or backend.

Direct text and outgoing images or GIFs. No group UI, calls, full history import or safety-number verification. The client can receive events it does not display. Remote deletion events are matched by conversation, sender and timestamp. Avoid sensitive conversations in this prototype.

Local tests simulate pairing with a null number, reconnecting by ACI, filtering QR capabilities, UI interaction, release metadata and checksums. The new media and sync requests have been tested locally with synthetic data. Live delivery is unverified.

## Build

Use Rust stable for Windows MSVC and Visual Studio C++ build tools with the Windows SDK resource compiler (rc.exe). Run cargo test --release --locked and cargo build --release --locked. The resulting executable is under target/release. The network bridge uses JSON-RPC over local process pipes. No listening port is opened.

Upstream projects
- https://github.com/AsamK/signal-cli/releases/tag/v0.14.11
- https://github.com/AsamK/signal-cli/issues/2140
- https://github.com/adoptium/temurin25-binaries/releases/latest

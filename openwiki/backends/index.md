# Files

- [Telegram backend (grammers)](telegram.md) - How Rondine connects to Telegram with grammers 0.11 — API credentials, terminal and in-window sign-in, the private sqlite session, connection retries, the per-request dispatcher, live update translation, peer-id mapping, media download, account settings, and call signaling via the external tgcall helper.
- [WhatsApp backend (whatsapp-rust)](whatsapp.md) - The optional, unofficial WhatsApp backend built on whatsapp-rust 0.9 — QR or pair-code linking, the whatsapp.db session with the 0.9 backup migration, the local JSON/JSONL archive with hot-chat cache and lid→phone merging, event handling, presence re-emission, the request dispatcher, and the VoIP call manager.

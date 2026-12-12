# Files

- [Telegram backend (grammers)](telegram.md) - How Rondine connects to Telegram with grammers 0.11 — API credentials, terminal and in-window sign-in, the private sqlite session, connection retries, the per-request dispatcher, live update translation, peer-id mapping and media download.
- [WhatsApp backend (whatsapp-rust)](whatsapp.md) - The optional, unofficial WhatsApp backend built on whatsapp-rust 0.7 — QR or pair-code linking, the whatsapp.db session, the local JSON/JSONL archive with hot-chat cache and id mapping, event handling, presence re-emission, and the request dispatcher. Calls are documented as future work behind disabled voip features.

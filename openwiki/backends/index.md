# Files

- [Telegram backend (grammers)](telegram.md) - How Rondine connects to Telegram with grammers 0.11 — API credentials, terminal and in-window sign-in, the private sqlite session, the per-request dispatcher, live update translation, peer-id mapping, media download, account settings and folders, and the MTProto phone-call signaling that drives the rondine-tgcall side-car.
- [WhatsApp backend (whatsapp-rust)](whatsapp.md) - The optional, unofficial WhatsApp backend built on whatsapp-rust 0.7 — QR or pair-code linking, the whatsapp.db session, the local JSON/JSONL archive with hot-chat cache and id mapping, event handling, presence re-emission, the request dispatcher, and the 1:1 voice/video calls in wa/call.rs.

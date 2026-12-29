# Decouple native ChessBase importing from PlyByte

CBVault already produces authoritative typed ChessDB records; PlyByte stores them through its native mutation interface. The optional facade dependency unnecessarily ties registry resolution and version cadence. Remove it from the public core/facade without replacing typed imports by PGN, duplication or expensive copies. Keep application and standalone CLI conversion on the direct native stream. A removed public feature is a pre-1.0 breaking interface: recommend 0.4.0, not hiding it in a patch.

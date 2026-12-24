package com.termux.terminal;

import java.util.Arrays;
import java.nio.charset.StandardCharsets;

/**
 * The session interface used by Termux's TerminalView. The owner supplies the
 * PTY transport. All emulator access happens on the Android UI thread.
 */
public final class TerminalSession extends TerminalOutput {
    public interface Client extends TerminalSessionClient {
        boolean local();
        void input(byte[] data, int offset, int length);
        void grid(int columns, int rows, int cellWidth, int cellHeight);
    }

    private final Client client;
    private TerminalEmulator emulator;
    private boolean decoding, replay;

    private static final byte[] XTERM_DA2 = "\033[>41;320;0c".getBytes(StandardCharsets.US_ASCII);
    private static final byte[] JEG_DA2 = "\033[>41;9;0c".getBytes(StandardCharsets.US_ASCII);

    public TerminalSession(Client client) { this.client = client; }

    public TerminalEmulator getEmulator() { return emulator; }

    public void updateSize(int columns, int rows, int cellWidth, int cellHeight) {
        columns = Math.max(4, Math.min(600, columns));
        rows = Math.max(4, Math.min(300, rows));
        if (emulator == null) {
            emulator = new TerminalEmulator(this, columns, rows, cellWidth, cellHeight, 3000, client);
        } else {
            emulator.resize(columns, rows, cellWidth, cellHeight);
        }
        client.grid(columns, rows, cellWidth, cellHeight);
    }

    /** Historical status queries must never inject replies into the current shell. */
    public void receive(byte[] data, int historicalBytes) {
        decoding = true;
        try {
            if (historicalBytes > 0) {
                replay = true;
                emulator.append(data, historicalBytes);
                if (historicalBytes == data.length) return;
                data = Arrays.copyOfRange(data, historicalBytes, data.length);
            }
            replay = false;
            emulator.append(data, data.length);
        } finally {
            decoding = false;
            replay = false;
        }
    }

    @Override public void write(byte[] data, int offset, int length) {
        if (replay || length == 0) return;
        // Termux reports xterm patch 320. That makes Vim run round after
        // round of XTGETTCAP probes. Across a network their replies can reach
        // the shell after Vim quits. Identify this remote frontend's firmware
        // instead. Explicit terminfo queries and SGR colors are unaffected.
        if (decoding && !client.local() && offset == 0 && length == XTERM_DA2.length
                && Arrays.equals(data, XTERM_DA2)) {
            client.input(JEG_DA2, 0, JEG_DA2.length);
        } else {
            client.input(data, offset, length);
        }
    }

    public void writeCodePoint(boolean alt, int codePoint) {
        if (!Character.isValidCodePoint(codePoint) || (codePoint >= 0xd800 && codePoint <= 0xdfff)) return;
        write((alt ? "\033" : "") + new String(Character.toChars(codePoint)));
    }

    // Clipboard access is reserved for the user-facing selection and paste controls.
    @Override public void onCopyTextToClipboard(String text) {
        if (!decoding) client.onCopyTextToClipboard(this, text);
    }
    @Override public void onPasteTextFromClipboard() {
        if (!decoding) client.onPasteTextFromClipboard(this);
    }
    @Override public void titleChanged(String oldTitle, String newTitle) { client.onTitleChanged(this); }
    @Override public void onColorsChanged() { client.onColorsChanged(this); }
    @Override public void onBell() { if (!replay) client.onBell(this); }
}

package dev.jeg.mobile;

import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.SharedPreferences;
import android.util.TypedValue;
import android.view.*;
import android.view.inputmethod.*;
import android.widget.*;
import com.termux.terminal.*;
import com.termux.view.TerminalView;
import com.termux.view.TerminalViewClient;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.Properties;
import java.util.concurrent.*;

/** One continuous terminal grid. Only the PTY echoes text and moves the cursor. */
final class TerminalPane implements TerminalSession.Client, TerminalViewClient {
    private static final int MAX_INPUT = 16 * 1024;
    private final Workbench host;
    private final SharedPreferences prefs;
    final Remote connection;
    final String target;
    final TerminalView view;
    private TerminalSession session;
    private LocalPty local;
    private TerminalControls controls;
    private static final String FONT="terminal.font.sp";
    private float font;
    private int pixels;
    private int rows, cols;
    private boolean rendered, sending, flushPosted, discarding, ended;
    private final ByteArrayOutputStream pending = new ByteArrayOutputStream();
    private volatile int generation;
    private volatile boolean attached;
    int token;
    // Only advance alongside the emulator on the UI thread.
    Direct.Position position;

    private static String rgb(int color) {
        return String.format(java.util.Locale.ROOT, "#%06x",color & 0xffffff);
    }

    static void scheme(ThemeFiles.Palette p) {
        Properties colors=new Properties();
        colors.setProperty("background",rgb(p.terminalBackground));
        colors.setProperty("foreground",rgb(p.terminalForeground));
        colors.setProperty("cursor",rgb(p.cursor));
        for(int i=0;i<16;i++) colors.setProperty("color"+i,rgb(p.get("ansi"+i)));
        TerminalColors.COLOR_SCHEME.updateWith(colors);
    }

    // Change indexed defaults in place. Leave the grid, selection, scroll
    // position, active program and literal 24-bit cell colors untouched.
    void recolor(ThemeFiles.Palette p) {
        TerminalEmulator emulator=session.getEmulator();
        if(emulator!=null) {
            TerminalColors colors=emulator.mColors;
            for(int i=0;i<16;i++) colors.reset(i);
            colors.reset(TextStyle.COLOR_INDEX_FOREGROUND);
            colors.reset(TextStyle.COLOR_INDEX_BACKGROUND);
            colors.reset(TextStyle.COLOR_INDEX_CURSOR);
        }
        view.setBackgroundColor(p.terminalBackground);
        view.invalidate();
    }

    TerminalPane(Workbench host, SharedPreferences prefs, Remote connection, String target) {
        this.host = host;
        this.prefs = prefs;
        this.connection = connection;
        this.target = target;
        view = new TerminalView(host, null) {
            @Override public InputConnection onCreateInputConnection(EditorInfo editor) {
                InputConnection base=super.onCreateInputConnection(editor);
                if(base==null) return null;
                // TYPE_NULL requests raw keys and can disable the keyboard's
                // rich clipboard even when contentMimeTypes is present.
                editor.inputType=android.text.InputType.TYPE_CLASS_TEXT
                        | android.text.InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
                        | android.text.InputType.TYPE_TEXT_FLAG_MULTI_LINE;
                editor.imeOptions|=EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING | EditorInfo.IME_ACTION_NONE;
                editor.contentMimeTypes=new String[]{"image/*"};
                return new InputConnectionWrapper(base,false) {
                    @Override public boolean commitContent(InputContentInfo content,int flags,android.os.Bundle opts) {
                        if(!content.getDescription().hasMimeType("image/*")) return false;
                        boolean grant=(flags & INPUT_CONTENT_GRANT_READ_URI_PERMISSION)!=0;
                        return pasteImage(content.getContentUri(),grant?content:null);
                    }
                    @Override public boolean performContextMenuAction(int action) {
                        if(action!=android.R.id.paste) return super.performContextMenuAction(action);
                        TerminalPane.this.paste();
                        return true;
                    }
                };
            }
        };
        view.setTerminalViewClient(this);
        view.setFocusable(true);
        view.setFocusableInTouchMode(true);
        // Android's default keyboard-focus highlight tints every terminal
        // pixel with translucent white. The block cursor indicates focus.
        view.setDefaultFocusHighlightEnabled(false);
        view.setBackgroundColor(host.appearance.active.terminalBackground);
        view.setVerticalScrollBarEnabled(true);
        view.setScrollBarStyle(View.SCROLLBARS_INSIDE_OVERLAY);
        view.setContentDescription(target == null ? "Android shell" : "Terminal " + target);
        view.setIsTerminalViewKeyLoggingEnabled(false);
        // Earlier builds wrote 13sp even when the user never zoomed.
        float old=prefs.getFloat("terminalFont",13f);
        setFont(prefs.getFloat(FONT,old==13f?defaultFont():old));
        session = new TerminalSession(this);
        view.attachSession(session);
    }

    private AgentChat.Messages transcript;
    private final java.util.ArrayList<AgentTranscript.Entry> bubbles=new java.util.ArrayList<>();
    private ListView conversation;
    private boolean queued;
    private final Runnable renderTranscript=()->{
        queued=false;
        if(transcript==null || session.getEmulator()==null || !current()) return;
        String text=session.getEmulator().getScreen().getTranscriptText();
        if(text.length()>64000) text=text.substring(text.length()-64000);
        var next=LiveTranscript.parse(text);
        if(next.equals(bubbles)) return;
        boolean follow=bubbles.isEmpty() || !conversation.canScrollVertically(1);
        bubbles.clear();
        bubbles.addAll(next);
        transcript.notifyDataSetChanged();
        if(follow) conversation.setSelection(Math.max(0,bubbles.size()-1));
    };

    private void queueTranscript() {
        if(transcript==null || queued) return;
        queued=true;
        host.ui.postDelayed(renderTranscript,100);
    }

    void mount(LinearLayout parent,boolean chat) {
        token=host.page;
        if(view.getParent() instanceof ViewGroup previous) previous.removeView(view);
        FrameLayout grid=new FrameLayout(host);
        grid.setPadding(host.dp(4),0,host.dp(4),0);
        grid.addView(view,-1,-1);
        host.fill(parent,grid);
        if(chat) {
            // Keep the emulator laid out for PTY dimensions and VT decoding.
            view.setVisibility(View.INVISIBLE);
            conversation=new ListView(host);
            conversation.setDivider(null);
            conversation.setPadding(0,host.dp(6),0,host.dp(10));
            transcript=new AgentChat.Messages(host,bubbles,true,host::openChatFile);
            conversation.setAdapter(transcript);
            grid.addView(conversation,-1,-1);
            TextView waiting=host.label("Waiting for terminal…","muted");
            waiting.setGravity(Gravity.CENTER);
            grid.addView(waiting,-1,-1);
            conversation.setEmptyView(waiting);
            queueTranscript();
        } else {
            view.setVisibility(View.VISIBLE);
            controls=new TerminalControls(host,this,grid,parent);
            view.requestFocus();
        }
        view.post(()->{
            if(current()) host.getSystemService(InputMethodManager.class)
                    .hideSoftInputFromWindow(view.getWindowToken(),0);
        });
        onTitleChanged(session);
    }

    int localPid() { return local==null || ended?0:local.shellPid; }
    boolean finished() { return ended; }
    @Override public boolean local() { return connection == null; }
    private boolean current() { return token == host.page; }

    // The system picker can stop the activity and suspend the direct stream.
    private android.net.Uri pickedImage;

    boolean isAttached() { return attached; }

    void setAttached(boolean value) {
        if (!value) {
            generation++;
            pending.reset();
            sending = false;
            if(controls!=null) { controls.control(); controls.alt(); controls.resetShift(); }
        }
        attached = value;
    }

    // Only consume a pending pick after the resumed grid has processed its
    // first frame. Transient detach notifications can arrive more than once.
    void resumeImage() {
        if(pickedImage==null || !attached || !current()) return;
        android.net.Uri uri=pickedImage;
        pickedImage=null;
        pasteImage(uri,null);
    }

    void cancelImage() {
        if(pickedImage!=null && current()) host.toast("Terminal disconnected. Choose the image again.");
        pickedImage=null;
    }

    void unmount() {
        host.ui.removeCallbacks(renderTranscript);
        queued=false;
        bubbles.clear();
        transcript=null;
        conversation=null;
        pickedImage=null;
        if (!local()) setAttached(false);
        if(controls!=null) controls.unmount();
        controls=null;
        if (view.isSelectingText()) view.stopTextSelectionMode();
        host.ui.removeCallbacks(resize);
        host.ui.removeCallbacks(persistFont);
        if(zoomed) saveFont();
        // A retained grid must not keep the entire previous page alive.
        if(connection instanceof Direct && view.getParent() instanceof ViewGroup parent)
            parent.removeView(view);
    }

    void close() {
        if (local != null) local.close();
    }

    private void setFont(float sp) {
        font = Math.min(32f, Math.max(7f, sp));
        int next = Math.round(TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, font,
                host.getResources().getDisplayMetrics()));
        if (pixels == next) return;
        pixels = next;
        view.setTextSize(pixels);
        view.invalidate();
    }

    private float defaultFont() {
        // Use about 76 columns in portrait, respecting Android's font scale.
        int width=host.getResources().getConfiguration().smallestScreenWidthDp;
        return Math.min(11f,Math.max(8f,(width-8)/(76f*.6f)));
    }
    private boolean zoomed;
    private void saveFont() { prefs.edit().putFloat(FONT,font).apply(); zoomed=false; }
    void resetFont() {
        host.ui.removeCallbacks(persistFont);
        zoomed=false;
        prefs.edit().remove(FONT).remove("terminalFont").apply();
        setFont(defaultFont());
        showSize();
    }
    private final Runnable persistFont = this::saveFont;

    @Override public float onScale(float factor) {
        setFont(font * factor);
        zoomed=true;
        showSize();
        host.ui.removeCallbacks(persistFont);
        host.ui.postDelayed(persistFont, 250);
        return 1f;
    }

    String dimensions() {
        return String.format(java.util.Locale.getDefault(),"%d × %d  ·  %.1f sp",cols,rows,font);
    }
    void showSize() { if(controls!=null) controls.displaySize(dimensions()); }
    boolean hidePad() { return controls!=null && controls.hidePad(); }
    void showPad() { if(controls!=null) controls.showPad(); }

    @Override public void grid(int columns, int lines, int width, int height) {
        cols = columns;
        rows = lines;

        if (local()) {
            if (ended) return;
            try {
                if (local == null) {
                    local = new LocalPty(host.getFilesDir(), host.getCacheDir(), cols, rows, width, height, new Shell());
                    setAttached(true);
                } else local.resize(cols, rows, width, height);
            } catch (IOException | RuntimeException | LinkageError e) {
                ended = true;
                host.problem("Cannot start Android shell", new IOException(e.getMessage(), e));
            }
        } else if (attached) {
            host.ui.removeCallbacks(resize);
            host.ui.postDelayed(resize, 90);
        }
    }

    private final Runnable resize = this::syncGrid;
    void syncGrid() {
        if (!current() || !attached || rows == 0 || local()) return;
        host.ui.removeCallbacks(resize);
        int r = rows, c = cols, version = generation;
        host.async("Cannot resize terminal", () -> {
            if (current() && version == generation) connection.resize(target, r, c);
            return () -> {};
        });
    }

    void receive(byte[] data, int history, boolean reset) {
        // Reconnect within a generation preserves the decoder, including a
        // split UTF-8 sequence. Replaying a fresh history needs an empty grid.
        if (reset && rendered) {
            if (view.isSelectingText()) view.stopTextSelectionMode();
            session = new TerminalSession(this);
            view.attachSession(session);
        }
        session.receive(data, history);
        rendered = true;
        view.onScreenUpdated();
        queueTranscript();
    }

    private final class Shell implements LocalPty.Listener {
        public void output(byte[] bytes) throws InterruptedException {
            FutureTask<Void> update = new FutureTask<>(() -> {
                if (!host.isDestroyed()) receive(bytes, 0, false);
                return null;
            });
            host.ui.post(update);
            try { update.get(); }
            catch (ExecutionException e) { failed(new IOException("Cannot render the shell", e)); }
        }
        public void finished(int status) {
            host.ui.post(() -> {
                ended = true;
                setAttached(false);
                if (current()) host.localEnded(status);
            });
        }
        public void failed(IOException error) {
            host.ui.post(() -> { if (current()) host.problem("Android shell", error); });
        }
    }

    // Batch an IME commit or paste into one write. Bound outstanding input and
    // never replay a key after the session changes or the connection drops.
    @Override public void input(byte[] data, int offset, int length) {
        if (!attached || !current() || discarding) return;
        if (pending.size() + length > MAX_INPUT) {
            // An IME may emit a paste one character at a time. Dropping only
            // the first part could execute the remaining text as a command.
            pending.reset();
            discarding = true;
            host.ui.post(() -> discarding = false);
            host.toast("Terminal input exceeded 16 KiB. Paste a smaller block.");
            return;
        }
        pending.write(data, offset, length);
        if (!sending && !flushPosted) {
            flushPosted = true;
            host.ui.post(this::flush);
        }
    }

    private void flush() {
        flushPosted = false;
        if (!attached || pending.size() == 0 || sending) return;
        byte[] data = pending.toByteArray();
        pending.reset();
        sending = true;
        int version = generation;
        Runnable done = () -> host.ui.post(() -> {
            if (generation != version) return;
            sending = false;
            flush();
        });
        if (local()) {
            local.write(data, done);
            return;
        }
        host.worker.execute(() -> {
            if (!current() || generation != version) return;
            try {
                connection.send(target, data);
                done.run();
            } catch (Exception error) {
                host.ui.post(() -> {
                    if (!current() || generation != version) return;
                    pending.reset();
                    sending = false;
                    host.problem("Terminal input failed", error);
                });
            }
        });
    }

    void keyboard() { host.showKeyboard(view); }

    void toggleKeyboard() {
        if(CommandPalette.keyboardVisible(view))
            host.getSystemService(InputMethodManager.class).hideSoftInputFromWindow(view.getWindowToken(),0);
        else keyboard();
    }

    void key(int code) {
        if(!current()) return;
        if(ended && local()) { host.terminal(); return; }
        if(!attached) return;
        view.requestFocus();
        int mode=(readControlKey()?KeyHandler.KEYMOD_CTRL:0) | (readAltKey()?KeyHandler.KEYMOD_ALT:0);
        if(controls!=null && controls.shiftedArrow(code)) mode|=KeyHandler.KEYMOD_SHIFT;
        view.handleKeyCode(code,mode);
    }
    void paste() { onPasteTextFromClipboard(session); }

    void imageMenu() {
        if(host.offerSharedImage(this)) return;
        if(!attached) { host.toast("Wait for the terminal to connect."); return; }
        host.dialog().setTitle(local()?"Paste image":"Send image to "+host.hostName)
                .setItems(new String[]{"Paste clipboard image","Choose image…"},(dialog,index)->{
                    if(!current()) return;
                    if(index==1) { host.pickImage(); return; }
                    // The dialog still has window focus here. Android can deny
                    // clipboard reads during the transition back to the terminal.
                    ClipData clip=clipboard();
                    if(!pasteClipboardImage(clip,true)) host.toast("No clipboard image. Try Choose image.");
                }).setNegativeButton("Cancel",null).show();
    }

    private ClipData clipboard() {
        try { return host.getSystemService(ClipboardManager.class).getPrimaryClip(); }
        catch(SecurityException denied) { return null; }
    }

    private boolean pasteClipboardImage(ClipData clip,boolean imageOnly) {
        if(clip==null) return false;
        for(int i=0;i<clip.getItemCount();i++) {
            android.net.Uri uri=clip.getItemAt(i).getUri();
            if(uri==null || !"content".equals(uri.getScheme())) continue;
            boolean image=imageOnly || clip.getDescription().hasMimeType("image/*");
            if(!image) {
                try {
                    String type=host.getContentResolver().getType(uri);
                    image=type!=null && type.startsWith("image/");
                } catch(SecurityException ignored) {}
            }
            if(image) {
                pasteImage(uri,null);
                return true;
            }
        }
        return false;
    }

    void imagePicked(android.net.Uri uri) {
        if(!attached && connection instanceof Direct && !ended) {
            pickedImage=uri;
            host.message("Waiting for the terminal to reconnect before sending the image…");
            return;
        }
        if(!attached) { host.toast("Terminal disconnected."); return; }
        pasteImage(uri,null);
    }

    private boolean uploading;
    private boolean pasteImage(android.net.Uri uri,InputContentInfo permission) {
        if(!current() || !attached || ended) return false;
        if(uri==null || !"content".equals(uri.getScheme())) {
            host.toast("Choose an image from an Android content provider.");
            return false;
        }
        if(uploading) { host.toast("An image is already uploading."); return false; }
        if(permission!=null) {
            try { permission.requestPermission(); }
            catch(SecurityException denied) {
                host.toast("Keyboard denied image access. Try Choose image.");
                return false;
            }
        }
        int page=token,version=generation;
        uploading=true;
        host.worker.execute(()->{
            try {
                if(page!=host.page || generation!=version) return;
                String path=TerminalImage.store(host,connection,uri);
                host.ui.post(()->{
                    if(page!=host.page) return;
                    if(version!=generation || !attached || ended) {
                        host.toast("Terminal disconnected. Image saved at "+path);
                        return;
                    }
                    session.getEmulator().paste(path);
                });
            } catch(Exception error) {
                host.ui.post(()->{
                    if(page!=host.page || version!=generation) return;
                    if(error instanceof TerminalImage.Unavailable) {
                        host.dialog().setTitle("Image unavailable")
                            .setMessage("Android could not open the image. In Firefox, long-press it and use Share image → Jeg, then tap Paste here. Or choose a saved copy.")
                            .setNegativeButton("Cancel",null)
                            .setPositiveButton("Choose image",(dialog,which)->{
                                if(current()) host.pickImage();
                            }).show();
                    } else host.problem("Cannot paste image",error);
                });
            } finally {
                host.ui.post(()->uploading=false);
                if(permission!=null) permission.releasePermission();
            }
        });
        return true;
    }

    @Override public void onCopyTextToClipboard(TerminalSession source,String text) {
        if(current()) host.getSystemService(ClipboardManager.class)
                .setPrimaryClip(ClipData.newPlainText("Terminal",text));
    }
    @Override public void onPasteTextFromClipboard(TerminalSession source) {
        if(!current() || host.offerSharedImage(this)) return;
        if(!attached) { host.toast("Wait for the terminal to connect."); return; }
        ClipData clip=clipboard();
        if(pasteClipboardImage(clip,false)) return;
        if(clip==null || clip.getItemCount()==0 || clip.getItemAt(0).getText()==null) {
            host.toast("No readable clipboard text or image. Try Choose image.");
            return;
        }
        String text=clip.getItemAt(0).getText().toString();
        if(text.getBytes(StandardCharsets.UTF_8).length>MAX_INPUT-12) {
            host.toast("Paste a block smaller than 16 KiB.");
        } else if(text.contains("\r") || text.contains("\n")) {
            host.dialog().setTitle("Paste multiple lines into this shell?")
                    .setMessage("The shell may run commands immediately.")
                    .setNegativeButton("Cancel",null).setPositiveButton("Paste",(d,w)->{
                        if(source==session && current() && attached) source.getEmulator().paste(text);
                    }).show();
        } else source.getEmulator().paste(text);
    }
    @Override public void onSingleTapUp(MotionEvent event) {
        if(hidePad()) return;
        if(ended && local()) host.terminal(); else keyboard();
    }
    @Override public boolean readControlKey() { return controls!=null && controls.control(); }
    @Override public boolean readAltKey() { return controls!=null && controls.alt(); }
    @Override public boolean readShiftKey() { return false; }
    @Override public boolean readFnKey() { return false; }
    @Override public boolean isTerminalViewSelected() { return true; }
    @Override public boolean shouldEnforceCharBasedInput() { return false; }
    @Override public boolean shouldUseCtrlSpaceWorkaround() { return true; }
    @Override public boolean shouldBackButtonBeMappedToEscape() { return false; }
    @Override public boolean onKeyDown(int code, KeyEvent event, TerminalSession s) {
        if (ended && local() && code == KeyEvent.KEYCODE_ENTER) { host.terminal(); return true; }
        if (code==KeyEvent.KEYCODE_PASTE || (event.isCtrlPressed() && event.isShiftPressed() && code == KeyEvent.KEYCODE_V)) {
            onPasteTextFromClipboard(s);
            return true;
        }
        return false;
    }
    @Override public boolean onKeyUp(int code, KeyEvent event) { return false; }
    @Override public boolean onLongPress(MotionEvent event) { return false; }
    @Override public boolean onCodePoint(int point, boolean control, TerminalSession s) {
        // Preserve terminal Ctrl+V (quoted insert) when there is no phone image.
        return control && (point=='v' || point=='V') && s==session && current() && attached
                && pasteClipboardImage(clipboard(),false);
    }
    @Override public Integer getTerminalCursorStyle() { return TerminalEmulator.TERMINAL_CURSOR_STYLE_BLOCK; }
    @Override public void onBell(TerminalSession source) {
        if (current()) view.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP);
    }
    @Override public void onColorsChanged(TerminalSession source) {
        TerminalEmulator emulator = source.getEmulator();
        if (emulator != null) view.setBackgroundColor(emulator.mColors.mCurrentColors[TextStyle.COLOR_INDEX_BACKGROUND]);
        view.invalidate();
    }
    @Override public void onTerminalCursorStateChange(boolean state) { view.invalidate(); }
    @Override public void onEmulatorSet() { onColorsChanged(session); }
    @Override public void copyModeChanged(boolean selected) {}
    @Override public void onTextChanged(TerminalSession source) {}
    @Override public void onTitleChanged(TerminalSession source) {
        if(current() && source==session && source.getEmulator()!=null)
            host.terminalTitle(source.getEmulator().getTitle());
    }
    @Override public void onSessionFinished(TerminalSession source) {}
    // Terminal logs can contain keys and output. Do not send them to logcat.
    @Override public void logError(String tag, String message) {}
    @Override public void logWarn(String tag, String message) {}
    @Override public void logInfo(String tag, String message) {}
    @Override public void logDebug(String tag, String message) {}
    @Override public void logVerbose(String tag, String message) {}
    @Override public void logStackTraceWithMessage(String tag, String message, Exception error) {}
    @Override public void logStackTrace(String tag, Exception error) {}
}

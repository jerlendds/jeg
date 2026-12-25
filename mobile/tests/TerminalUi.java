package dev.jeg.mobile.tests;

import android.app.*;
import android.content.Intent;
import android.graphics.*;
import android.os.Bundle;
import android.os.SystemClock;
import android.view.*;
import android.view.inputmethod.EditorInfo;
import android.widget.*;
import com.termux.terminal.TerminalEmulator;
import com.termux.terminal.TextStyle;
import com.termux.view.TerminalView;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.concurrent.*;
import java.util.function.BooleanSupplier;

/** Run only on a disposable emulator. Screenshot pixels are checked in memory and discarded. */
public final class TerminalUi extends Instrumentation {
    private Activity activity;
    private TerminalView terminal;
    private String expected;
    private boolean checkAppearance;
    private boolean checkImages;
    private boolean checkCommands;
    private final StringBuilder results = new StringBuilder();

    @Override public void onCreate(Bundle args) {
        super.onCreate(args);
        expected = args.getString("expected","local");
        checkImages = Boolean.parseBoolean(args.getString("images","false"));
        checkAppearance = Boolean.parseBoolean(args.getString("appearance","false"));
        checkCommands = Boolean.parseBoolean(args.getString("commands","false"));
        start();
    }
    private static void check(boolean value,String cause) {
        if(!value) throw new AssertionError(cause);
    }
    private <T> T ui(Callable<T> run) {
        FutureTask<T> task = new FutureTask<>(run);
        runOnMainSync(task);
        try { return task.get(); } catch (Exception e) { throw new AssertionError(e); }
    }
    private void await(String purpose, BooleanSupplier condition) {
        for(int i=0; i<130; i++) {
            if(ui(condition::getAsBoolean)) return;
            SystemClock.sleep(55);
        }
        throw new AssertionError("Timeout waiting for "+purpose);
    }
    private static View find(View view, Class<?> kind, String text) {
        if(kind.isInstance(view) && (text==null || (view instanceof TextView t && t.getText().toString().contains(text)))) return view;
        if(view instanceof ViewGroup group) {
            for(int i=0;i<group.getChildCount();i++) {
                View child=find(group.getChildAt(i),kind,text);
                if(child!=null) return child;
            }
        }
        return null;
    }
    private View root(){ return activity.getWindow().getDecorView(); }
    private TerminalEmulator grid(){ return terminal.mEmulator; }
    private String transcript(){ return grid().getScreen().getTranscriptText(); }
    private void type(String input) {
        ui(()->terminal.onCreateInputConnection(new EditorInfo()).commitText(input,1));
    }
    private void key(int code) {
        ui(()->{
            terminal.dispatchKeyEvent(new KeyEvent(KeyEvent.ACTION_DOWN,code));
            return terminal.dispatchKeyEvent(new KeyEvent(KeyEvent.ACTION_UP,code));
        });
    }
    private View described(String label) {
        java.util.ArrayList<View> buttons=new java.util.ArrayList<>();
        root().findViewsWithText(buttons,label,View.FIND_VIEWS_WITH_CONTENT_DESCRIPTION);
        for(View v:buttons) if(v.isShown()) return v;
        return null;
    }
    private void press(String label){
        ui(()->{
            View key=described(label);
            check(key!=null,"Missing "+label);
            return key.performClick();
        });
    }
    // Opt in on a disposable API 29+ emulator. Replaces its clipboard.
    private void imageCheck() throws Exception {
        android.content.ContentResolver resolver=activity.getContentResolver();
        android.content.ContentValues values=new android.content.ContentValues();
        values.put("_display_name","jeg-paste-test.png");
        values.put("mime_type","image/png");
        android.net.Uri uri=resolver.insert(android.provider.MediaStore.Images.Media.EXTERNAL_CONTENT_URI,values);
        check(uri!=null,"Failed to create test image");
        android.content.ClipboardManager clipboard=activity.getSystemService(android.content.ClipboardManager.class);
        try {
            Bitmap bitmap=Bitmap.createBitmap(320,480,Bitmap.Config.ARGB_8888);
            bitmap.eraseColor(Color.BLUE);
            try(java.io.OutputStream image=resolver.openOutputStream(uri)) {
                check(bitmap.compress(Bitmap.CompressFormat.PNG,100,image),"Encoding failed");
            } finally { bitmap.recycle(); }
            ui(()->{
                clipboard.setPrimaryClip(android.content.ClipData.newUri(resolver,"Screenshot",uri));
                return null;
            });
            for(int n=0;n<3;n++) {
                String marker="IMG"+n;
                type("test -s ");
                int start=ui(()->transcript().split("jeg-image-",-1).length);
                if(n==0) press("Paste");
                else if(n==2) {
                    ui(()->{
                        clipboard.clearPrimaryClip();
                        Intent share=new Intent(Intent.ACTION_SEND).setType("image/png")
                                .putExtra(Intent.EXTRA_STREAM,uri)
                                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                        callActivityOnNewIntent(activity,share);
                        return null;
                    });
                    press("Paste");
                    boolean confirmed=false;
                    for(int attempt=0;attempt<40 && !confirmed;attempt++) {
                        SystemClock.sleep(75);
                        var window=getUiAutomation().getRootInActiveWindow();
                        if(window==null || window.findAccessibilityNodeInfosByText("Paste shared image").isEmpty()) continue;
                        for(var node:window.findAccessibilityNodeInfosByText("Paste")) {
                            if(node.isClickable() && "Paste".equalsIgnoreCase(String.valueOf(node.getText())))
                                confirmed=node.performAction(android.view.accessibility.AccessibilityNodeInfo.ACTION_CLICK);
                        }
                    }
                    check(confirmed,"Shared image confirmation missing");
                } else check(ui(()->{
                    EditorInfo editor=new EditorInfo();
                    var input=terminal.onCreateInputConnection(editor);
                    check(java.util.Arrays.asList(editor.contentMimeTypes).contains("image/*"),"Missing image MIME");
                    var description=new android.content.ClipDescription("Screenshot",new String[]{"image/png"});
                    return input.commitContent(new android.view.inputmethod.InputContentInfo(uri,description,null),0,null);
                }),"Keyboard image rejected");
                // mksh appends a horizontal scroll marker on narrow grids.
                // The following test -s checks the path actually pasted.
                await("image path "+n,()->transcript().split("jeg-image-",-1).length>start &&
                        transcript().trim().matches("(?s).*\\.png\\s*<?"));
                command(" && echo "+marker);
                await("readable image",()->grid().getScreen().getTranscriptTextWithoutJoinedLines().contains("\n"+marker));
            }
            results.append("Clipboard, keyboard and shared image paste  ");
        } finally {
            ui(()->{clipboard.clearPrimaryClip();return null;});
            resolver.delete(uri,null,null);
        }
    }

    private void arrowCheck() {
        int rows=ui(()->grid().mRows),cols=ui(()->grid().mColumns);
        type("echo ARRW");
        press("Arrow keys");
        await("floating arrows",()->described("Up arrow")!=null && described("Down arrow")!=null &&
                described("Left arrow")!=null && described("Right arrow")!=null);
        check(ui(()->grid().mRows==rows && grid().mColumns==cols && terminal.hasFocus()),
                "Showing directional pad resized or unfocused the terminal");
        press("Shift arrows");
        check(ui(()->described("Shift arrows").isSelected()),"Shift did not latch");
        press("Arrow keys");
        press("Arrow keys");
        check(ui(()->!described("Shift arrows").isSelected()),"Shift leaked across pad dismissal");
        press("Left arrow");
        type("O");
        press("Enter");
        await("soft arrow and enter",()->grid().getScreen().getTranscriptTextWithoutJoinedLines().contains("\nARROW"));
        press("Arrow keys");
        await("dismiss pad",()->described("Left arrow")==null);
        results.append("Arrow pad + Enter  ");
    }
    private void command(String input) {type(input); key(KeyEvent.KEYCODE_ENTER);}
    private void renderCheck() {
        final int fg=0xfff99141, bg=0xff135397;
        TerminalEmulator e=grid();
        boolean cell=false;
        for(int y=0;y<e.mRows;y++) for(int x=0;x<e.mColumns;x++){
            long style=e.getScreen().getStyleAt(y,x);
            if (TextStyle.decodeBackColor(style)==bg && TextStyle.decodeForeColor(style)==fg) cell=true;
        }
        check(cell,"24-bit foreground/background lost in the terminal grid");
        Bitmap image=Bitmap.createBitmap(terminal.getWidth(),terminal.getHeight(),Bitmap.Config.ARGB_8888);
        terminal.draw(new Canvas(image));
        int[] row=new int[image.getWidth()];
        int back=0,front=0;
        java.util.Map<Integer,Integer> colors=new java.util.HashMap<>();
        for(int y=0;y<image.getHeight();y++){
            image.getPixels(row,0,row.length,0,y,row.length,1);
            for(int pixel:row){if(pixel==fg) front++; if(pixel==bg) back++;colors.merge(pixel,1,Integer::sum);}
        }
        image.recycle();
        StringBuilder samples=new StringBuilder();
        colors.entrySet().stream().sorted((l,r)->r.getValue()-l.getValue()).limit(7)
                .forEach(k->samples.append(Integer.toHexString(k.getKey())).append('=').append(k.getValue()).append(' '));
        check(front>0 && back>30,"24-bit colors missing on the rendered canvas, fg="+front+" bg="+back+
                " top="+terminal.getTopRow()+" "+samples);
    }
    private void screenshotCheck() {
        check(ui(()->(activity.getWindow().getAttributes().flags & WindowManager.LayoutParams.FLAG_SECURE)==0),
                "Workbench is blocking screenshots");
        // A direct View.draw() bypasses Android's secure window enforcement.
        // Check the system capture for our exact test background inside the PTY.
        Rect area=ui(()->{
            int[] location=new int[2];
            terminal.getLocationOnScreen(location);
            return new Rect(location[0],location[1],location[0]+terminal.getWidth(),
                    location[1]+terminal.getHeight());
        });
        for(int attempt=0;attempt<8;attempt++) {
            SystemClock.sleep(120);
            Bitmap capture=getUiAutomation().takeScreenshot();
            if(capture==null) continue;
            try {
                int matching=0;
                for(int y=area.top;y<Math.min(area.bottom,capture.getHeight());y+=2) {
                    for(int x=area.left;x<Math.min(area.right,capture.getWidth());x+=2) {
                        int pixel=capture.getPixel(x,y);
                        if(Math.abs(Color.red(pixel)-19)<4 && Math.abs(Color.green(pixel)-83)<4 &&
                                Math.abs(Color.blue(pixel)-151)<4 && ++matching>30) return;
                    }
                }
            } finally { capture.recycle(); }
        }
        throw new AssertionError("System screenshot is missing the terminal's truecolor test line");
    }
    private static void replace(Path path,byte[] content) throws IOException {
        Path pending=Files.createTempFile(path.getParent(),".replace-",".tmp");
        try {
            Files.write(pending,content);
            Files.move(pending,path,StandardCopyOption.ATOMIC_MOVE,StandardCopyOption.REPLACE_EXISTING);
        } finally { Files.deleteIfExists(pending); }
    }
    private static byte[] theme(String name,String color) {
        return ("{\"name\":\"Fixture\",\"author\":\"Test\",\"themes\":[{\"name\":\""+name+
                "\",\"appearance\":\"dark\",\"style\":{\"terminal.ansi.red\":\""+color+
                "\",\"editor.foreground\":\""+color+"\"}}]}").getBytes(StandardCharsets.UTF_8);
    }
    private void appearanceCheck() throws IOException {
        Path home=activity.getFilesDir().toPath(),settings=home.resolve("appearance.json");
        byte[] original=Files.exists(settings)?Files.readAllBytes(settings):null;
        Path fixture=Files.createTempFile(Files.createDirectories(home.resolve("themes")),"Fixture-",".tmp");
        Path file=fixture.resolveSibling(fixture.getFileName()+".json");
        String name=fixture.getFileName().toString();
        TerminalEmulator same=ui(this::grid);
        try {
            replace(file,theme(name,"#db9331"));
            replace(settings,("{\"theme\":\""+name+"\"}").getBytes(StandardCharsets.UTF_8));
            await("initial palette",()->grid().mColors.mCurrentColors[1]==0xffdb9331);
            replace(file,theme(name,"#88c7ab"));
            await("updated palette",()->grid().mColors.mCurrentColors[1]==0xff88c7ab);
            check(ui(()->terminal==find(root(),TerminalView.class,null) && same==grid()),
                    "Live theme recreated the terminal");
            ui(()->{ renderCheck(); return true; });
            results.append("Live palette + literal RGB  ");
            press("Edit view.js");
            await("view editor",()->find(root(),EditText.class,"import")!=null);
            EditText code=ui(()->(EditText)find(root(),EditText.class,"import"));
            check(ui(()->described("Undo")!=null && described("Redo")!=null &&
                    described("Save")!=null && described("Run")!=null &&
                    described("Extend selection")!=null && described("Editor options")!=null),
                    "Missing editor toolbar or coding strip");
            ui(()->{ code.setSelection(4); return true; });
            press("Extend selection");
            press("Left arrow");
            check(ui(()->code.getSelectionStart()==4 && code.getSelectionEnd()==3),
                    "Shift and Left did not extend selection");
            press("Extend selection");
            ui(()->{ code.append("// unsaved color test");code.setSelection(2,7);return true; });
            replace(file,theme(name,"#7abc9e"));
            await("editor restyle",()->code.getCurrentTextColor()==0xff7abc9e);
            check(ui(()->code==find(root(),EditText.class,"// unsaved color test")
                    && code.getSelectionStart()==2 && code.getSelectionEnd()==7),
                    "Changing appearance lost the buffer or selection");
            results.append("Unsaved editor + selection  ");
        } finally {
            if(original==null) Files.deleteIfExists(settings); else replace(settings,original);
            Files.deleteIfExists(file);
            Files.deleteIfExists(fixture);
        }
    }
    private void pinch(boolean expand) {
        ui(()-> {
            long down=SystemClock.uptimeMillis();
            MotionEvent.PointerCoords[] xy={new MotionEvent.PointerCoords(),new MotionEvent.PointerCoords()};
            MotionEvent.PointerProperties[] ids={new MotionEvent.PointerProperties(),new MotionEvent.PointerProperties()};
            for(int i=0;i<2;i++) {
                ids[i].id=i;
                ids[i].toolType=MotionEvent.TOOL_TYPE_FINGER;
                xy[i].pressure=1;
                xy[i].size=1;
                xy[i].y=terminal.getHeight()/2f;
            }
            for(int n=0;n<=16;n++) {
                float distance=terminal.getWidth()*(.12f+.02f*(expand?n:16-n));
                xy[0].x=terminal.getWidth()/2f-distance;
                xy[1].x=terminal.getWidth()/2f+distance;
                int action=switch(n) {
                    case 0->MotionEvent.ACTION_DOWN;
                    case 1->MotionEvent.ACTION_POINTER_DOWN | (1<<MotionEvent.ACTION_POINTER_INDEX_SHIFT);
                    case 15->MotionEvent.ACTION_POINTER_UP | (1<<MotionEvent.ACTION_POINTER_INDEX_SHIFT);
                    case 16->MotionEvent.ACTION_UP;
                    default->MotionEvent.ACTION_MOVE;
                };
                MotionEvent event=MotionEvent.obtain(down,down+n*16,action,(n==0 || n==16)?1:2,ids,xy,0,0,1,1,
                        0,0,InputDevice.SOURCE_TOUCHSCREEN,0);
                terminal.dispatchTouchEvent(event);
                event.recycle();
            }
            return true;
        });
    }
    private void checkSize() {
        SystemClock.sleep(480);
        String size=ui(()->grid().mRows+" "+grid().mColumns);
        command("stty size");
        await("remote size "+size,()->transcript().contains(size));
        results.append("PTY ").append(size.replace(' ','x')).append("  ");
    }

    // Drive the complete Activity dispatch path, including headers with no
    // clickable child. No test hooks or query access in the shipping app.
    private void drag(float start,float end,int distance,boolean cancel) {
        ui(()->{
            View content=activity.findViewById(android.R.id.content);
            int[] origin=new int[2];
            content.getLocationInWindow(origin);
            float density=content.getResources().getDisplayMetrics().density;
            long now=SystemClock.uptimeMillis();
            for(int i=0;i<=10;i++) {
                int action=i==0 ? MotionEvent.ACTION_DOWN : i<10 ? MotionEvent.ACTION_MOVE
                        : cancel ? MotionEvent.ACTION_CANCEL : MotionEvent.ACTION_UP;
                MotionEvent motion=MotionEvent.obtain(now,now+45*i,action,
                        origin[0]+(start+(end-start)*i/10)*content.getWidth(),
                        origin[1]+(distance<0 ? content.getHeight()-28*density : 28*density)+distance*i/10f*density,0);
                motion.setSource(InputDevice.SOURCE_TOUCHSCREEN);
                activity.dispatchTouchEvent(motion);
                motion.recycle();
            }
            return true;
        });
    }

    private View otherWindow(Class<?> kind,String title) {
        for(View decor:android.view.inspector.WindowInspector.getGlobalWindowViews()) {
            if(decor==root() || !decor.isShown()) continue;
            View candidate=find(decor,kind,title);
            if(candidate!=null) return candidate;
        }
        return null;
    }

    private EditText query() {
        EditText field=(EditText)otherWindow(EditText.class,null);
        return field!=null && "Select a command…".equals(String.valueOf(field.getHint())) ? field : null;
    }

    private void swipeUpCommands() {
        drag(.5f,.52f,-84,false);
        await("command drawer",()->query()!=null && query().hasWindowFocus());
        checkSearchActivation();
    }

    private void checkSearchActivation() {
        SystemClock.sleep(400);
        check(ui(()->!query().hasFocus()),"Palette focused search on open");
        check(ui(()->{
            ListView list=(ListView)otherWindow(ListView.class,null);
            TextView result=(TextView)list.getChildAt(0);
            for(TextView view:new TextView[]{query(),result})
                if(view.getPaint().measureText("iii")>=view.getPaint().measureText("WWW")) return false;
            return true;
        }),"Palette search and commands must use proportional type");
        if(android.os.Build.VERSION.SDK_INT>=30)
            check(ui(()->!query().getRootWindowInsets().isVisible(WindowInsets.Type.ime())),
                    "Palette opened the keyboard");
        ui(()->{
            EditText field=query();
            long now=SystemClock.uptimeMillis();
            for(int action:new int[]{MotionEvent.ACTION_DOWN,MotionEvent.ACTION_UP}) {
                MotionEvent event=MotionEvent.obtain(now,now,action,field.getWidth()/2f,field.getHeight()/2f,0);
                try { field.dispatchTouchEvent(event); } finally { event.recycle(); }
            }
            return true;
        });
        await("search focus after tap",()->query().hasFocus());
    }

    private void filter(String text,int count) {
        ui(()->{
            EditText q=query();
            q.selectAll();
            return q.onCreateInputConnection(new EditorInfo()).commitText(text,1);
        });
        await("results for "+text,()->{
            ListView list=(ListView)otherWindow(ListView.class,null);
            return list!=null && list.getCount()==count;
        });
    }

    private void commandCheck() {
        check(android.os.Build.VERSION.SDK_INT>=29,"Palette instrumentation needs Android 10+");
        TerminalEmulator same=ui(this::grid);
        int rows=ui(()->grid().mRows),cols=ui(()->grid().mColumns);
        drag(.5f,.5f,222,false); // Former title-bar gesture
        drag(.5f,.5f,-24,false);
        drag(.22f,.22f,-245,false);
        drag(.5f,.97f,-204,false);
        drag(.5f,.5f,-250,true);
        check(ui(()->query()==null),"Downward, short, side, diagonal or cancelled swipe opened commands");
        java.util.List<Integer> changes=new java.util.ArrayList<>();
        View.OnLayoutChangeListener resize=(v,l,t,r,b,ol,ot,or,ob)->{
            if(b-t!=ob-ot) changes.add(b-t);
        };
        ui(()->{terminal.addOnLayoutChangeListener(resize);return true;});
        swipeUpCommands();
        filter("no_such_entry",0);
        check(ui(()->otherWindow(TextView.class,"No matching commands")!=null),"Missing empty state");
        // Dispatch this pair through the dialog synchronously. An injected
        // key can still be in the IME when the next commit changes the list.
        ui(()->{
            View decor=query().getRootView();
            for(int action:new int[]{KeyEvent.ACTION_DOWN,KeyEvent.ACTION_UP})
                check(decor.dispatchKeyEvent(new KeyEvent(action,KeyEvent.KEYCODE_ENTER)),
                        "Enter escaped the empty palette");
            return true;
        });
        check(ui(()->query()!=null),"An empty result ran a command");
        filter("sIzE   rEsET",1);
        filter("zoom",3);
        ui(()->{
            java.util.ArrayList<View> buttons=new java.util.ArrayList<>();
            query().getRootView().findViewsWithText(buttons,"Clear search",View.FIND_VIEWS_WITH_CONTENT_DESCRIPTION);
            return buttons.get(0).performClick();
        });
        check(ui(()->query().length()==0 && query().hasFocus()),"Clear lost the query focus");
        filter("show",3);
        sendKeyDownUpSync(KeyEvent.KEYCODE_DPAD_DOWN);
        await("down selection",()->{
            View row=otherWindow(TextView.class,"Show dimensions");
            return row!=null && row.isActivated();
        });
        sendKeyDownUpSync(KeyEvent.KEYCODE_DPAD_UP);
        SystemClock.sleep(450);
        check(ui(()->{
            EditText q=query();
            int[] pos=new int[2]; q.getLocationOnScreen(pos);
            Rect bounds=new Rect(); q.getWindowVisibleDisplayFrame(bounds);
            return pos[1]>=bounds.top && pos[1]+q.getHeight()<=bounds.bottom;
        }),"Search field outside visible area");
        check(ui(()->grid()==same && grid().mRows==rows && grid().mColumns==cols),
                "Searching resized the shell from "+rows+"x"+cols+" to "+ui(()->grid().mRows+"x"+grid().mColumns));
        ui(()->{query().onEditorAction(EditorInfo.IME_ACTION_GO);return true;});
        await("arrow command",()->query()==null && described("Left arrow")!=null && terminal.hasWindowFocus());
        press("Arrow keys");
        check(ui(()->terminal.hasFocus() && !transcript().contains("no_such_entry") && grid()==same),
                "Search reached the PTY or lost its focus");
        ui(()->{
            long now=SystemClock.uptimeMillis();
            for(int action:new int[]{KeyEvent.ACTION_DOWN,KeyEvent.ACTION_UP})
                activity.dispatchKeyEvent(new KeyEvent(now,now,action,KeyEvent.KEYCODE_P,0,
                        KeyEvent.META_CTRL_ON | KeyEvent.META_SHIFT_ON));
            return true;
        });
        await("Ctrl+Shift+P",()->query()!=null && query().hasWindowFocus());
        checkSearchActivation();
        filter("ssh",1);
        sendKeyDownUpSync(KeyEvent.KEYCODE_ESCAPE);
        await("cancelled palette",()->query()==null && terminal.hasWindowFocus());
        SystemClock.sleep(360);
        ui(()->{terminal.removeOnLayoutChangeListener(resize);return true;});
        check(changes.isEmpty(),"Opening or closing the palette resized the terminal "+changes);
        results.append("Command swipe + filter + selection + IME + shortcut + cancel  ");
        if(!expected.equals("local")) return;
        swipeUpCommands();
        filter("edit view.js",1);
        sendKeyDownUpSync(KeyEvent.KEYCODE_ENTER);
        await("open editor by command",()->find(root(),EditText.class,"import")!=null && activity.hasWindowFocus());
        EditText code=ui(()->(EditText)find(root(),EditText.class,"import"));
        ui(()->{code.append("// unsaved command test");code.setSelection(4,8);return true;});
        swipeUpCommands();
        filter("return",1);
        sendKeyDownUpSync(KeyEvent.KEYCODE_ENTER);
        await("discard warning",()->otherWindow(Button.class,"Keep editing")!=null);
        ui(()->otherWindow(Button.class,"Keep editing").performClick());
        await("unsaved buffer",()->code.hasWindowFocus() && code.getSelectionStart()==4 &&
                code.getSelectionEnd()==8 && code.getText().toString().endsWith("// unsaved command test"));
        swipeUpCommands();
        filter("return",1);
        sendKeyDownUpSync(KeyEvent.KEYCODE_ENTER);
        await("discard command fixture",()->otherWindow(Button.class,"Discard")!=null);
        ui(()->otherWindow(Button.class,"Discard").performClick());
        await("unchanged terminal",()->terminal.isAttachedToWindow() && terminal.hasWindowFocus() && grid()==same);
        results.append("Guarded navigation  ");
    }
    @Override public void onStart() {
        Bundle report=new Bundle();
        try {
            boolean local=expected.equals("local");
            activity=startActivitySync(new Intent().setClassName("dev.jeg.mobile","dev.jeg.mobile.Workbench")
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK));
            String shortcut=local?"Android shell":"Resume terminal";
            await("launcher",()->find(root(),Button.class,shortcut)!=null);
            check(ui(()->find(root(),TextView.class,"Terminal opens")!=null &&
                    find(root(),TextView.class,"Mobile mods")!=null &&
                    find(root(),TerminalView.class,null)==null),"Missing launcher stats or shortcuts");
            ui(()->find(root(),Button.class,shortcut).performClick());
            await("expected test shell",()-> {
                terminal=(TerminalView)find(root(),TerminalView.class,null);
                if(terminal==null || grid()==null) return false;
                if(local) return find(root(),TextView.class,"Android shell")!=null;
                if(transcript().isEmpty()) return false;
                return expected.startsWith("/tmp/") && find(root(),TextView.class,"10.0.2.2:")!=null
                        && described(expected)!=null;
            });
            SystemClock.sleep(570);
            check(ui(()->terminal==find(root(),TerminalView.class,null) && terminal.hasFocus() &&
                    terminal.onCheckIsTextEditor() && find(root(),EditText.class,null)==null),"Terminal is not the input focus");
            if(local) check(ui(()->!transcript().isEmpty()),"No local prompt");
            command("printf '\\033[2J\\033[H\\033[38;2;249;145;65;48;2;19;83;151mRGB_TEST██\\033[0m\\n'");
            await("color print",()->grid().getSelectedText(0,0,11,0).startsWith("RGB_TEST██"));
            ui(()->{ renderCheck();return true; });
            results.append("Truecolor pixels  ");
            screenshotCheck();
            results.append("System screenshot  ");
            type("echo DIRXT");
            key(KeyEvent.KEYCODE_DPAD_LEFT);
            key(KeyEvent.KEYCODE_DEL);
            type("EC");
            key(KeyEvent.KEYCODE_ENTER);
            await("cursor and Backspace",()->grid().getScreen().getTranscriptTextWithoutJoinedLines().contains("\nDIRECT"));
            results.append("IME + hardware input  ");
            if(checkImages) imageCheck();
            arrowCheck();
            if(!local) {
                command("vim -Nu NONE -i NONE -n -X");
                await("Vim alternate screen",()->grid().isAlternateBufferActive());
                type("iJEG_VIM_TEST");
                await("Vim insert",()->transcript().contains("JEG_VIM_TEST"));
                if(checkCommands) {
                    commandCheck();
                    type("_STILL_INSERTING");
                    await("Vim after palette",()->grid().isAlternateBufferActive()
                            && transcript().contains("JEG_VIM_TEST_STILL_INSERTING"));
                }
                press("Escape"); type(":q!"); key(KeyEvent.KEYCODE_ENTER);
                await("restored primary buffer",()->!grid().isAlternateBufferActive() && transcript().contains("RGB_TEST"));
                results.append("Vim  ");
            }
            checkSize();
            int original=ui(()->grid().mColumns);
            pinch(true);
            await("spread",()->grid().mColumns<original);
            checkSize();
            int larger=ui(()->grid().mColumns);
            pinch(false);
            await("pinch",()->grid().mColumns>larger);
            checkSize();
            if(local) {
                drag(.01f,.70f,0,false);
                await("terminal drawer",()->{
                    View title=find(root(),TextView.class,"Terminals");
                    return title!=null && title.isShown() && title.getParent().getParent() instanceof View panel
                            && panel.getTranslationX()==0;
                });
                drag(.65f,.04f,0,false);
                await("drawer dismissed",()->!find(root(),TextView.class,"Terminals").isShown());
                check(ui(()->terminal.isAttachedToWindow()),"Drawer replaced terminal");
                results.append("drawer  ");
            }
            if(local && checkCommands) commandCheck();
            if(local && checkAppearance) {
                command("printf '\\033[2J\\033[H\\033[38;2;249;145;65;48;2;19;83;151mRGB_TEST██\\033[0m\\n'");
                await("second color print",()->grid().getSelectedText(0,0,11,0).startsWith("RGB_TEST██"));
                appearanceCheck();
            }
            report.putString("stream","PASS: "+results);
            finish(Activity.RESULT_OK,report);
        } catch(Throwable error) {
            report.putString("stream","FAIL: "+results+" "+android.util.Log.getStackTraceString(error));
            finish(Activity.RESULT_CANCELED,report);
        }
    }
}

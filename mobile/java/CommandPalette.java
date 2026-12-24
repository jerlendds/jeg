package dev.jeg.mobile;

import android.animation.Animator;
import android.animation.AnimatorListenerAdapter;
import android.animation.ValueAnimator;
import android.app.Activity;
import android.app.Dialog;
import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.Color;
import android.graphics.Rect;
import android.graphics.Typeface;
import android.graphics.drawable.*;
import android.os.Build;
import android.text.*;
import android.view.*;
import android.view.animation.PathInterpolator;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.*;
import java.util.List;
import dev.jeg.mobile.ThemeFiles.Palette;

/** A separate input window keeps search text out of the PTY and the editor. */
final class CommandPalette extends Dialog {
    /** Only the app header watches for a pull. Touches in the grid, document
     *  and system status bar keep their normal handlers. */
    static final class Header extends LinearLayout {
        private final Runnable open;
        private final int slop;
        private float x,y,distance;
        private boolean tracking;

        Header(Context host,Runnable open) {
            super(host);
            this.open=open;
            slop=ViewConfiguration.get(host).getScaledTouchSlop();
        }

        @Override public boolean dispatchTouchEvent(MotionEvent event) {
            int action=event.getActionMasked();
            if(action==MotionEvent.ACTION_DOWN) {
                x=event.getX(); y=event.getY();
                tracking=Math.abs(x-getWidth()/2f)<=getWidth()*.20f;
                float density=getResources().getDisplayMetrics().density;
                distance=Math.max(112*density,Math.min(184*density,getRootView().getHeight()*.2f));
            } else if(action==MotionEvent.ACTION_CANCEL || event.getPointerCount()!=1) {
                tracking=false;
            } else if(tracking) {
                float dy=event.getY()-y, dx=Math.abs(event.getX()-x);
                if(dy < -slop || (dx>2*slop && dx>dy*.65f)) tracking=false;
                if(action==MotionEvent.ACTION_UP) {
                    boolean accepted=tracking && dy>=distance;
                    tracking=false;
                    if(accepted) {
                        MotionEvent cancel=MotionEvent.obtain(event);
                        cancel.setAction(MotionEvent.ACTION_CANCEL);
                        super.dispatchTouchEvent(cancel);
                        cancel.recycle();
                        performHapticFeedback(HapticFeedbackConstants.VIRTUAL_KEY);
                        open.run();
                        return true;
                    }
                }
            }
            return super.dispatchTouchEvent(event) || tracking;
        }
    }

    private final Activity host;
    private final Commands commands;
    private final FrameLayout backdrop;
    private final LinearLayout sheet,bar;
    private final ListView list;
    private final TextView empty;
    private final EditText search;
    private final ImageButton clear;
    private final Results adapter=new Results();
    private List<Commands.Entry> matches;
    private int selected;
    private Palette colors;
    private ValueAnimator motion;
    private float progress;
    private boolean opening=true, closing, compact;
    private boolean imeAnimating;
    private Runnable pendingClose;
    private final int hostInputMode;
    private final View previousInput;

    CommandPalette(Activity host,Commands commands,Palette colors) {
        super(host,android.R.style.Theme_Material_NoActionBar);
        this.host=host;
        this.commands=commands;
        this.colors=colors;
        hostInputMode=host.getWindow().getAttributes().softInputMode;
        previousInput=keyboardVisible(host.getWindow().getDecorView())?host.getCurrentFocus():null;
        setTitle("Command palette");
        Window window=getWindow();
        window.setWindowAnimations(0);
        window.setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
        window.clearFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND);
        window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE |
                WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE);

        sheet=new LinearLayout(host);
        sheet.setOrientation(LinearLayout.VERTICAL);
        sheet.setClickable(true);
        sheet.setClipToPadding(false);
        sheet.setElevation(dp(12));
        sheet.setPadding(dp(8),dp(10),dp(8),dp(8));
        backdrop=new FrameLayout(host) {
            @Override protected void onMeasure(int w,int h) {
                int visible=Math.max(0,MeasureSpec.getSize(h)-getPaddingTop()-getPaddingBottom());
                // The IME can shrink this window. Don't take two thirds of
                // the already reduced space or the results become a sliver.
                int full=host.getWindow().getDecorView().getHeight();
                setCompact(visible<dp(144));
                int margin=compact?0:Math.min(dp(56),visible/9);
                sheet.getLayoutParams().height=Math.min((full>0?full:visible)*2/3,visible-margin);
                super.onMeasure(w,h);
            }
        };
        backdrop.setOnClickListener(v->close(null));
        if(Build.VERSION.SDK_INT>=30) followKeyboard(window);
        backdrop.addView(sheet,new FrameLayout.LayoutParams(-1,-2,Gravity.BOTTOM));
        sheet.addOnLayoutChangeListener((v,l,t,r,b,ol,ot,or,ob)->position(progress));
        FrameLayout results=new FrameLayout(host);
        sheet.addView(results,new LinearLayout.LayoutParams(-1,0,1));
        list=new ListView(host);
        list.setDivider(null);
        list.setSelector(new ColorDrawable(Color.TRANSPARENT));
        list.setScrollBarSize(dp(2));
        list.setVerticalFadingEdgeEnabled(true);
        list.setFadingEdgeLength(dp(12));
        list.setPadding(dp(2),0,dp(2),dp(3));
        list.setFocusable(false);
        list.setOnItemClickListener((parent,v,index,id)->execute(index));
        results.addView(list);
        empty=new TextView(host);
        empty.setText("No matching commands");
        empty.setGravity(Gravity.CENTER);
        empty.setTextSize(15);
        empty.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        results.addView(empty);
        list.setEmptyView(empty);
        matches=commands.search("");
        list.setAdapter(adapter);

        bar=new LinearLayout(host);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setElevation(dp(4));
        LinearLayout.LayoutParams bottom=new LinearLayout.LayoutParams(-1,-2);
        bottom.topMargin=dp(5);
        sheet.addView(bar,bottom);
        search=new EditText(host);
        search.setHint("Select a command…");
        search.setSingleLine();
        search.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        search.setImeOptions(EditorInfo.IME_ACTION_GO | EditorInfo.IME_FLAG_NO_EXTRACT_UI |
                EditorInfo.IME_FLAG_NO_FULLSCREEN | EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
        search.setTypeface(Typeface.MONOSPACE);
        search.setTextSize(15);
        search.setSaveEnabled(false);
        search.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO);
        search.setBackground(null);
        search.setMinHeight(dp(50));
        search.setPaddingRelative(dp(16),dp(8),0,dp(8));
        search.setFilters(new InputFilter[]{new InputFilter.LengthFilter(128)});
        search.setOnEditorActionListener((v,action,event)->{ execute(selected);return true; });
        bar.addView(search,new LinearLayout.LayoutParams(0,-2,1));
        clear=new ImageButton(host);
        clear.setImageResource(R.drawable.clear);
        clear.setContentDescription("Close command palette");
        clear.setOnClickListener(v->{
            if(search.length()==0) close(null);
            else { search.getText().clear(); search.requestFocus(); }
        });
        bar.addView(clear,dp(52),dp(48));
        search.addTextChangedListener(new TextWatcher() {
            public void beforeTextChanged(CharSequence s,int start,int count,int after) {}
            public void onTextChanged(CharSequence s,int start,int before,int count) {}
            public void afterTextChanged(Editable text) {
                clear.setContentDescription(text.length()==0?"Close command palette":"Clear search");
                matches=commands.search(text.toString());
                selected=0;
                adapter.notifyDataSetChanged();
                list.setSelection(0);
            }
        });
        setContentView(backdrop);
        restyle(colors);
        search.requestFocus();
    }

    // A landscape keyboard can leave just 95dp for both the search field
    // and the list. Keep a full result visible and selectable above it.
    private void setCompact(boolean small) {
        if(small==compact) return;
        compact=small;
        sheet.setPadding(dp(8),dp(small?2:10),dp(8),dp(small?2:8));
        search.setMinHeight(dp(small?40:50));
        clear.getLayoutParams().height=dp(small?40:48);
        ((LinearLayout.LayoutParams)bar.getLayoutParams()).topMargin=dp(small?2:5);
    }

    // Both windows can receive the palette's IME insets. Resizing the
    // workbench underneath it sends a spurious SIGWINCH to a running TUI.
    @Override protected void onStart() {
        super.onStart();
        if(previousInput==null) host.getWindow().setSoftInputMode(
                (hostInputMode & ~WindowManager.LayoutParams.SOFT_INPUT_MASK_ADJUST)
                        | WindowManager.LayoutParams.SOFT_INPUT_ADJUST_NOTHING);
    }

    @Override protected void onStop() {
        if(pendingClose!=null) {
            backdrop.removeCallbacks(pendingClose);
            pendingClose=null;
        }
        if(previousInput==null) host.getWindow().setSoftInputMode(hostInputMode);
        super.onStop();
    }

    static boolean keyboardVisible(View view) {
        if(Build.VERSION.SDK_INT>=30 && view.getRootWindowInsets()!=null)
            return view.getRootWindowInsets().isVisible(WindowInsets.Type.ime());
        Rect visible=new Rect();
        view.getWindowVisibleDisplayFrame(visible);
        return view.getRootView().getHeight()-visible.bottom>100*view.getResources().getDisplayMetrics().density;
    }

    // Use each intermediate inset instead of waiting for adjustResize at the
    // end of the IME animation. Older Android versions resize the dialog.
    @android.annotation.TargetApi(30)
    private void followKeyboard(Window window) {
        window.setDecorFitsSystemWindows(false);
        class Insets extends WindowInsetsAnimation.Callback implements View.OnApplyWindowInsetsListener {
            private WindowInsetsAnimation ime;
            private WindowInsets target;
            Insets() { super(DISPATCH_MODE_STOP); }
            private void apply(WindowInsets insets) {
                android.graphics.Insets space=insets.getInsets(WindowInsets.Type.systemBars()
                        | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime());
                backdrop.setPadding(space.left,space.top,space.right,space.bottom);
                if(pendingClose!=null && !imeAnimating && !insets.isVisible(WindowInsets.Type.ime())) {
                    backdrop.removeCallbacks(pendingClose);
                    backdrop.post(pendingClose);
                }
            }
            @Override public void onPrepare(WindowInsetsAnimation animation) {
                if((animation.getTypeMask() & WindowInsets.Type.ime())!=0) {
                    ime=animation;
                    imeAnimating=true;
                }
            }
            @Override public WindowInsets onApplyWindowInsets(View view,WindowInsets insets) {
                target=insets;
                if(ime==null) apply(insets);
                return WindowInsets.CONSUMED;
            }
            @Override public WindowInsets onProgress(WindowInsets insets,List<WindowInsetsAnimation> running) {
                apply(insets);
                return insets;
            }
            @Override public void onEnd(WindowInsetsAnimation animation) {
                if(ime!=animation) return;
                ime=null;
                imeAnimating=false;
                if(target!=null) apply(target);
            }
        }
        Insets listener=new Insets();
        backdrop.setOnApplyWindowInsetsListener(listener);
        backdrop.setWindowInsetsAnimationCallback(listener);
    }

    private int dp(int n) { return Math.round(n*host.getResources().getDisplayMetrics().density); }

    private GradientDrawable round(int color,int radius) {
        GradientDrawable d=new GradientDrawable();
        d.setColor(color); d.setCornerRadius(dp(radius));
        return d;
    }

    private Drawable touch(int color) {
        return new RippleDrawable(ColorStateList.valueOf(0x32000000 | (colors.get("accent")&0xffffff)),
                round(color,24),null);
    }

    void restyle(Palette p) {
        colors=p;
        Appearance.systemBars(getWindow(),p);
        if(Build.VERSION.SDK_INT>=30) getWindow().setStatusBarColor(Color.TRANSPARENT);
        int radius=dp(28);
        GradientDrawable background=round(p.get("background"),0);
        background.setCornerRadii(new float[]{radius,radius,radius,radius,0,0,0,0});
        sheet.setBackground(background);
        bar.setBackground(round(p.get(p.dark()?"raised":"surface"),32));
        search.setTextColor(p.get("foreground"));
        search.setHintTextColor(p.get("muted"));
        Appearance.styleInput(search,p);
        clear.setColorFilter(p.get("muted"));
        clear.setBackground(touch(Color.TRANSPARENT));
        empty.setTextColor(p.get("muted"));
        adapter.notifyDataSetChanged();
    }

    private final class Results extends BaseAdapter {
        @Override public int getCount() { return matches.size(); }
        @Override public Commands.Entry getItem(int index) { return matches.get(index); }
        @Override public long getItemId(int index) { return index; }
        @Override public View getView(int index,View reused,ViewGroup parent) {
            TextView row=(TextView)reused;
            if(row==null) {
                row=new TextView(host);
                row.setGravity(Gravity.CENTER_VERTICAL);
                row.setTypeface(Typeface.MONOSPACE);
                row.setTextSize(15);
                row.setMinimumHeight(dp(44));
                row.setPadding(dp(12),dp(7),dp(12),dp(7));
            }
            row.setText(getItem(index).title);
            row.setTextColor(colors.get("foreground"));
            row.setActivated(index==selected);
            row.setBackground(touch(index==selected?colors.get("selected"):Color.TRANSPARENT));
            return row;
        }
    }

    private void move(int step) {
        if(matches.isEmpty()) return;
        selected=Math.floorMod(selected+step,matches.size());
        adapter.notifyDataSetChanged();
        if(selected<=list.getFirstVisiblePosition() || selected>=list.getLastVisiblePosition())
            list.setSelection(selected);
        list.announceForAccessibility(matches.get(selected).title);
    }

    private void execute(int index) {
        if(index>=0 && index<matches.size()) close(matches.get(index).run);
    }

    @Override public boolean dispatchKeyEvent(KeyEvent event) {
        int code=event.getKeyCode();
        boolean down=event.getAction()==KeyEvent.ACTION_DOWN;
        switch(code) {
            case KeyEvent.KEYCODE_DPAD_UP,KeyEvent.KEYCODE_DPAD_DOWN -> {
                if(down) move(code==KeyEvent.KEYCODE_DPAD_UP?-1:1);
            }
            case KeyEvent.KEYCODE_ENTER,KeyEvent.KEYCODE_NUMPAD_ENTER,KeyEvent.KEYCODE_DPAD_CENTER -> {
                if(down && event.getRepeatCount()==0) execute(selected);
            }
            case KeyEvent.KEYCODE_ESCAPE -> { if(down) close(null); }
            default -> { return super.dispatchKeyEvent(event); }
        }
        return true;
    }

    @Override public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if(focused && opening && !closing) {
            opening=false;
            search.post(()->{
                if(isShowing() && !closing)
                    host.getSystemService(InputMethodManager.class).showSoftInput(search,0);
            });
            animateTo(1,240,null);
        }
    }

    private void position(float fraction) {
        progress=fraction;
        sheet.setTranslationY((1-fraction)*sheet.getHeight());
        backdrop.setBackgroundColor(Color.argb(Math.round(158*fraction),0,0,0));
    }

    private void animateTo(float target,int millis,Runnable done) {
        stopMotion();
        if(!ValueAnimator.areAnimatorsEnabled() || target==progress) {
            position(target);
            if(done!=null) done.run();
            return;
        }
        ValueAnimator next=ValueAnimator.ofFloat(progress,target);
        motion=next;
        next.setDuration(Math.round(millis*Math.abs(target-progress)));
        next.setInterpolator(target==1?new PathInterpolator(.2f,0,0,1):new PathInterpolator(.4f,0,1,1));
        next.addUpdateListener(a->position((float)a.getAnimatedValue()));
        next.addListener(new AnimatorListenerAdapter() {
            @Override public void onAnimationEnd(Animator animation) {
                if(motion!=animation) return;
                motion=null;
                if(done!=null) done.run();
            }
        });
        next.start();
    }

    private void stopMotion() {
        ValueAnimator old=motion;
        motion=null;
        if(old!=null) old.cancel();
    }

    @Override public void onBackPressed() { close(null); }

    private void close(Runnable action) {
        if(closing) return;
        closing=true;
        boolean restore=action==null && previousInput!=null;
        if(!restore)
            host.getSystemService(InputMethodManager.class).hideSoftInputFromWindow(search.getWindowToken(),0);
        Runnable finish=()->{
            dismiss();
            if(host.isFinishing() || host.isDestroyed()) return;
            if(restore && host instanceof Workbench workbench) workbench.showKeyboard(previousInput);
            if(action!=null) action.run();
        };
        animateTo(0,155,()->{
            // A keyboard can outlast the sheet. Restoring adjustResize in
            // that interval briefly reflows the underlying terminal.
            if(previousInput==null && Build.VERSION.SDK_INT>=30 &&
                    (imeAnimating || keyboardVisible(backdrop))) {
                pendingClose=finish;
                // IMEs that cancel an animation may never send its end.
                backdrop.postDelayed(finish,350);
            } else finish.run();
        });
    }

    @Override public void dismiss() {
        stopMotion();
        super.dismiss();
    }
}

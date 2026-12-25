package dev.jeg.mobile;

import android.content.res.ColorStateList;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.*;
import android.os.Bundle;
import android.view.*;
import android.view.accessibility.AccessibilityNodeInfo;
import android.widget.*;
import dev.jeg.mobile.ThemeFiles.Palette;
import static android.view.KeyEvent.*;

/** Terminal shortcuts are siblings of the focused grid. The arrow pad overlays it. */
final class TerminalControls {
    private final Workbench host;
    private final TerminalPane pane;
    private final FrameLayout grid;
    private final LinearLayout pad, dots;
    private final ImageButton directions;
    private final Button ctrl, alt, shift;
    private final Pages pages;
    private final TextView dimensions;
    private final Runnable hideSize;
    private int page;

    TerminalControls(Workbench host,TerminalPane pane,FrameLayout grid,LinearLayout body) {
        this.host=host;
        this.pane=pane;
        this.grid=grid;
        dimensions=new TextView(host);
        dimensions.setTextSize(12);
        dimensions.setTypeface(Typeface.MONOSPACE);
        dimensions.setPadding(dp(12),dp(6),dp(12),dp(6));
        dimensions.setVisibility(View.GONE);
        dimensions.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        hideSize=()->dimensions.setVisibility(View.GONE);
        FrameLayout.LayoutParams position=new FrameLayout.LayoutParams(-2,-2,Gravity.TOP|Gravity.CENTER_HORIZONTAL);
        position.topMargin=dp(8);
        grid.addView(dimensions,position);

        LinearLayout dock=host.row();
        dock.setGravity(Gravity.CENTER);
        dock.setLayoutDirection(View.LAYOUT_DIRECTION_LTR);
        dock.setPadding(dp(11),dp(5),dp(11),dp(6));
        body.addView(dock);
        pages=new Pages();
        pages.setClipToOutline(true);
        dock.addView(pages,new LinearLayout.LayoutParams(0,dp(48),1.7f));
        LinearLayout keys=page();
        key(keys,"esc","Escape",KEYCODE_ESCAPE);
        ctrl=modifier(keys,"ctrl","Control");
        alt=modifier(keys,"alt","Alt");
        key(keys,"tab","Tab",KEYCODE_TAB);
        icon(keys,R.drawable.clipboard,"Paste",pane::paste);
        ImageButton erase=icon(keys,R.drawable.erase,"Backspace",()->pane.key(KEYCODE_DEL));
        repeat(erase,KEYCODE_DEL);
        directions=icon(keys,R.drawable.arrows,"Arrow keys",this::togglePad);

        LinearLayout navigation=page();
        key(navigation,"home","Home",KEYCODE_MOVE_HOME);
        key(navigation,"end","End",KEYCODE_MOVE_END);
        key(navigation,"pg↑","Page up",KEYCODE_PAGE_UP);
        key(navigation,"pg↓","Page down",KEYCODE_PAGE_DOWN);
        key(navigation,"del","Delete",KEYCODE_FORWARD_DEL);
        key(navigation,"ins","Insert",KEYCODE_INSERT);
        for(int first:new int[]{1,7}) {
            LinearLayout functions=page();
            for(int n=first;n<first+6;n++) key(functions,"F"+n,"F"+n,KEYCODE_F1+n-1);
        }
        dots=host.row();
        dots.setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_NO);
        for(int n=0;n<pages.count;n++) {
            LinearLayout.LayoutParams dot=new LinearLayout.LayoutParams(dp(3),dp(3));
            dot.setMargins(dp(1),0,dp(1),dp(3));
            dots.addView(new View(host),dot);
        }
        pages.addView(dots,new FrameLayout.LayoutParams(-2,-2,Gravity.BOTTOM|Gravity.CENTER_HORIZONTAL));

        LinearLayout tools=host.row();
        tools.setClipToOutline(true);
        LinearLayout.LayoutParams actions=new LinearLayout.LayoutParams(0,dp(48),1);
        actions.leftMargin=dp(7);
        dock.addView(tools,actions);
        ImageButton enter=icon(tools,R.drawable.enter,"Enter",()->pane.key(KEYCODE_ENTER));
        separator(tools);
        icon(tools,R.drawable.keyboard,"Toggle keyboard",pane::toggleKeyboard);
        separator(tools);
        icon(tools,R.drawable.mobile_code,"Edit view.js",host::editor);
        separator(tools);
        icon(tools,R.drawable.photo,"Paste image",pane::imageMenu);

        pad=host.column();
        pad.setLayoutDirection(View.LAYOUT_DIRECTION_LTR);
        pad.setGravity(Gravity.CENTER);
        pad.setPadding(dp(8),dp(8),dp(8),dp(8));
        pad.setElevation(dp(6));
        pad.setVisibility(View.GONE);
        pad.setClickable(true);
        LinearLayout upper=host.row(),lower=host.row();
        upper.setGravity(Gravity.CENTER);
        lower.setGravity(Gravity.CENTER);
        pad.addView(upper);
        pad.addView(lower);
        shift=modifier(upper,"Shift","Shift arrows");
        shift.setLayoutParams(new LinearLayout.LayoutParams(dp(45),dp(39)));
        arrow(upper,"Up",KEYCODE_DPAD_UP,0);
        upper.addView(new Space(host),dp(45),dp(39));
        arrow(lower,"Left",KEYCODE_DPAD_LEFT,-90);
        arrow(lower,"Down",KEYCODE_DPAD_DOWN,180);
        arrow(lower,"Right",KEYCODE_DPAD_RIGHT,90);
        FrameLayout.LayoutParams overlay=new FrameLayout.LayoutParams(dp(158),dp(100),Gravity.BOTTOM|Gravity.LEFT);
        overlay.bottomMargin=dp(15);
        grid.addView(pad,overlay);
        directions.addOnLayoutChangeListener((v,l,t,r,b,ol,ot,or,ob)->placePad());
        grid.addOnLayoutChangeListener((v,l,t,r,b,ol,ot,or,ob)->placePad());
        host.style(p->{
            for(View group:new View[]{pages,tools}) {
                GradientDrawable background=round(p.get("surface"),16);
                background.setStroke(Math.max(1,dp(1)),p.get("border"));
                group.setBackground(background);
            }
            dimensions.setTextColor(p.get("foreground"));
            dimensions.setBackground(round(p.get("popover"),16));
            pad.setBackground(round(p.get("popover"),16));
            enter.setBackground(touch(p,p.get("selected"),14));
            enter.setColorFilter(p.get("accent"));
            updateDots(p);
            styleDirections(p);
        });
    }

    private int dp(int value) { return host.dp(value); }
    private GradientDrawable round(int color,int radius) {
        GradientDrawable d=new GradientDrawable();
        d.setColor(color);
        d.setCornerRadius(dp(radius));
        return d;
    }

    private RippleDrawable touch(Palette p,int fill,int radius) {
        int ink=(p.get("accent")&0xffffff)|0x40000000;
        return new RippleDrawable(ColorStateList.valueOf(ink),round(fill,radius),null);
    }

    private void separator(LinearLayout row) {
        View divider=new View(host);
        LinearLayout.LayoutParams params=new LinearLayout.LayoutParams(dp(1),dp(21));
        params.gravity=Gravity.CENTER_VERTICAL;
        row.addView(divider,params);
        host.style(p->divider.setBackgroundColor(p.get("border")));
    }

    private LinearLayout page() {
        LinearLayout row=host.row();
        row.setPadding(dp(5),0,dp(5),0);
        row.setVisibility(pages.count++==0?View.VISIBLE:View.GONE);
        pages.addView(row,-1,-1);
        return row;
    }

    private void add(LinearLayout row,View key,String label) {
        key.setMinimumWidth(0);
        key.setMinimumHeight(0);
        key.setPadding(0,0,0,0);
        key.setContentDescription(label);
        key.setStateListAnimator(null);
        row.addView(key,new LinearLayout.LayoutParams(0,-1,1));
    }

    private Button textKey(LinearLayout row,String text,String label) {
        Button b=new Button(host);
        b.setAllCaps(false);
        b.setText(text);
        b.setSingleLine();
        b.setMinWidth(0);
        b.setMinHeight(0);
        b.setTypeface(Typeface.MONOSPACE);
        b.setTextSize(11.5f);
        b.setAutoSizeTextTypeUniformWithConfiguration(8,12,1,android.util.TypedValue.COMPLEX_UNIT_SP);
        add(row,b,label);
        host.style(p->styleText(b,p));
        return b;
    }

    private void styleText(Button b,Palette p) {
        b.setTextColor(p.get(b.isActivated()?"accent":"foreground"));
        b.setBackground(touch(p,b.isActivated()?p.get("selected"):Color.TRANSPARENT,12));
    }

    private void key(LinearLayout row,String text,String name,int code) {
        textKey(row,text,name).setOnClickListener(v->pane.key(code));
    }

    private Button modifier(LinearLayout row,String text,String label) {
        Button button=textKey(row,text,label);
        button.setOnClickListener(v->{
            button.setActivated(!button.isActivated());
            button.setSelected(button.isActivated());
            styleText(button,host.appearance.active);
        });
        return button;
    }

    private ImageButton icon(LinearLayout row,int image,String label,Runnable action) {
        ImageButton key=new ImageButton(host);
        key.setImageResource(image);
        key.setScaleType(ImageView.ScaleType.CENTER_INSIDE);
        key.setOnClickListener(v->action.run());
        add(row,key,label);
        host.style(p->{
            key.setColorFilter(p.get("foreground"));
            key.setBackground(touch(p,Color.TRANSPARENT,12));
        });
        return key;
    }

    private void arrow(LinearLayout row,String name,int code,int rotation) {
        ImageButton key=icon(row,R.drawable.chevron,name+" arrow",()->pane.key(code));
        key.setRotation(rotation);
        LinearLayout.LayoutParams size=new LinearLayout.LayoutParams(dp(39),dp(39));
        size.setMargins(dp(3),dp(3),dp(3),dp(3));
        key.setLayoutParams(size);
        host.style(p->key.setBackground(touch(p,p.get("surface"),9)));
        repeat(key,code);
    }

    private void repeat(View key,int code) {
        Runnable send=new Runnable() {
            public void run() {
                if(!key.isPressed() || !key.isShown()) return;
                pane.key(code);
                key.postDelayed(this,64);
            }
        };
        key.setOnLongClickListener(v->{send.run();return true;});
        key.setOnTouchListener((v,event)->{
            if(event.getActionMasked()!=MotionEvent.ACTION_MOVE) key.removeCallbacks(send);
            return false;
        });
    }

    private boolean consume(Button modifier) {
        if(!modifier.isActivated()) return false;
        modifier.setActivated(false);
        modifier.setSelected(false);
        styleText(modifier,host.appearance.active);
        return true;
    }
    boolean shiftedArrow(int code) {
        return shift.isActivated() && (code==KEYCODE_DPAD_LEFT || code==KEYCODE_DPAD_RIGHT
                || code==KEYCODE_DPAD_UP || code==KEYCODE_DPAD_DOWN);
    }
    void resetShift() { consume(shift); }
    boolean control() { return consume(ctrl); }
    boolean alt() { return consume(alt); }
    void unmount() {
        dimensions.removeCallbacks(hideSize);
        hidePad();
        control();
        alt();
    }

    void displaySize(String text) {
        dimensions.setText(text);
        dimensions.setVisibility(View.VISIBLE);
        dimensions.removeCallbacks(hideSize);
        dimensions.postDelayed(hideSize,1500);
    }

    private void placePad() {
        if(pad.getVisibility()!=View.VISIBLE || !directions.isLaidOut()) return;
        int[] key=new int[2],area=new int[2];
        directions.getLocationInWindow(key);
        grid.getLocationInWindow(area);
        int width=pad.getLayoutParams().width;
        int center=key[0]-area[0]+directions.getWidth()/2;
        pad.setTranslationX(Math.max(0,Math.min(grid.getWidth()-width-dp(8),center-width/2-dp(4))));
    }

    private void styleDirections(Palette p) {
        boolean shown=pad.getVisibility()==View.VISIBLE;
        directions.setSelected(shown);
        directions.setColorFilter(p.get(shown?"accent":"foreground"));
    }
    private void togglePad() {
        if(!hidePad()) showPad();
    }
    void showPad() {
        if(page!=0) pages.select(0);
        pad.setVisibility(View.VISIBLE);
        placePad();
        styleDirections(host.appearance.active);
    }
    boolean hidePad() {
        if(pad.getVisibility()!=View.VISIBLE) return false;
        resetShift();
        pad.setVisibility(View.GONE);
        styleDirections(host.appearance.active);
        return true;
    }

    private void updateDots(Palette p) {
        for(int i=0;i<dots.getChildCount();i++) {
            View dot=dots.getChildAt(i);
            dot.setBackground(round(p.get("foreground"),2));
            dot.setAlpha(i==page?1f:.32f);
        }
    }

    /** Discrete pages keep every key whole, including at narrow widths. */
    private final class Pages extends FrameLayout {
        private int count;
        private float startX,startY;
        private final int slop;
        Pages() {
            super(host);
            slop=ViewConfiguration.get(host).getScaledTouchSlop();
            setImportantForAccessibility(View.IMPORTANT_FOR_ACCESSIBILITY_YES);
        }

        private boolean select(int next) {
            if(next<0 || next>=count) return false;
            hidePad();
            getChildAt(page).setVisibility(GONE);
            page=next;
            getChildAt(page).setVisibility(VISIBLE);
            updateDots(host.appearance.active);
            sendAccessibilityEvent(android.view.accessibility.AccessibilityEvent.TYPE_VIEW_SCROLLED);
            return true;
        }

        @Override public boolean onInterceptTouchEvent(MotionEvent event) {
            if(event.getActionMasked()==MotionEvent.ACTION_DOWN) {
                startX=event.getX(); startY=event.getY();
            }
            float dx=Math.abs(event.getX()-startX);
            return event.getActionMasked()==MotionEvent.ACTION_MOVE && dx>slop && dx>Math.abs(event.getY()-startY);
        }

        @Override public boolean onTouchEvent(MotionEvent event) {
            float dx=event.getX()-startX;
            if(event.getActionMasked()==MotionEvent.ACTION_UP && Math.abs(dx)>2*slop)
                select(page+(dx<0?1:-1));
            return true;
        }

        @Override public void onInitializeAccessibilityNodeInfo(AccessibilityNodeInfo info) {
            super.onInitializeAccessibilityNodeInfo(info);
            info.setScrollable(true);
            if(page>0) info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_SCROLL_BACKWARD);
            if(page+1<count) info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_SCROLL_FORWARD);
        }

        @Override public boolean performAccessibilityAction(int action,Bundle args) {
            if(action==AccessibilityNodeInfo.ACTION_SCROLL_FORWARD) return select(page+1);
            if(action==AccessibilityNodeInfo.ACTION_SCROLL_BACKWARD) return select(page-1);
            return super.performAccessibilityAction(action,args);
        }
    }
}

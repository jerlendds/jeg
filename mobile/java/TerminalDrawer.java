package dev.jeg.mobile;

import android.animation.ValueAnimator;
import android.graphics.Rect;
import android.graphics.Typeface;
import android.os.Build;
import android.text.TextUtils;
import android.view.*;
import android.widget.*;
import java.util.Collections;
import dev.jeg.mobile.ThemeFiles.Palette;

/** Slides over the existing grid without resizing the PTY or changing pages. */
final class TerminalDrawer extends FrameLayout {
    private final Workbench host;
    private final View content, shade;
    private final LinearLayout panel, list;
    private final Runnable refresh;
    private final int slop;
    private float startX,startY,progress,origin;
    private boolean candidate,dragging,open;
    private ValueAnimator animation;

    TerminalDrawer(Workbench host,View content,Runnable refresh,Runnable settings,Runnable create) {
        super(host);
        this.host=host;
        this.content=content;
        this.refresh=refresh;
        slop=ViewConfiguration.get(host).getScaledTouchSlop();
        addView(content);
        shade=new View(host);
        shade.setBackgroundColor(0x99000000);
        shade.setOnClickListener(v->close());
        addView(shade);
        panel=host.column();
        panel.setClickable(true);
        panel.setElevation(dp(12));
        panel.setPadding(dp(14),dp(12),dp(14),dp(12));
        addView(panel,new LayoutParams(dp(356),-1,Gravity.LEFT));
        LinearLayout bar=host.row();
        bar.setGravity(Gravity.CENTER_VERTICAL);
        TextView title=host.label("Terminals","foreground");
        title.setTextSize(23);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        title.setLetterSpacing(-.03f);
        host.fill(bar,title);
        if(host.daemon!=null) bar.addView(host.icon(R.drawable.retry,"Refresh terminals",refresh));
        bar.addView(host.icon(R.drawable.clear,"Close terminals",this::close));
        panel.addView(bar);
        ScrollView scroll=new ScrollView(host);
        list=host.column();
        scroll.addView(list);
        host.fill(panel,scroll);
        if(create!=null) panel.addView(host.primary("+  New terminal",create),-1,-2);
        panel.addView(host.button(host.daemon==null?"Connect a computer":"Connections",settings),-1,-2);
        host.style(p->{
            panel.setBackgroundColor(p.get("chrome"));
            if(progress>0) refresh.run();
        });
        position(0);
    }

    private int dp(int n) { return host.dp(n); }

    void reset() { list.removeAllViews(); }

    void caption(String text) {
        TextView label=new TextView(host);
        label.setText(text);
        label.setTextColor(host.appearance.active.get("muted"));
        label.setTextSize(13);
        label.setPadding(dp(10),dp(16),dp(10),dp(7));
        list.addView(label);
    }

    static View entry(Workbench host,String name,String detail,boolean selected,boolean local,Runnable action) {
        Palette p=host.appearance.active;
        LinearLayout row=host.row();
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(host.dp(12),host.dp(12),host.dp(12),host.dp(12));
        host.touch(row,p.get(selected?"selected":"surface"),p.get("accent"));
        ImageView icon=new ImageView(host);
        icon.setImageResource(local?R.drawable.terminal:R.drawable.sessions);
        icon.setColorFilter(p.get(selected?"accent":"muted"));
        row.addView(icon);
        LinearLayout lines=host.column();
        lines.setPadding(host.dp(12),0,host.dp(6),0);
        host.fill(row,lines);
        for(int i=0;i<2;i++) {
            TextView text=new TextView(host);
            text.setSingleLine();
            text.setEllipsize(i==0?TextUtils.TruncateAt.END:TextUtils.TruncateAt.MIDDLE);
            text.setText(i==0?name:detail);
            text.setTextColor(p.get(i==0?(selected?"accent":"foreground"):"muted"));
            text.setTextSize(i==0?16:12);
            text.setTypeface(i==0?Typeface.DEFAULT_BOLD:Typeface.MONOSPACE);
            lines.addView(text,-1,-2);
        }
        if(selected) {
            TextView mark=new TextView(host);
            mark.setText("✓");
            mark.setTextSize(19);
            mark.setTextColor(p.get("accent"));
            row.addView(mark);
        }
        row.setSelected(selected);
        row.setFocusable(true);
        row.setOnClickListener(v->action.run());
        return row;
    }

    void add(String name,String detail,boolean selected,boolean local,Runnable action) {
        LinearLayout.LayoutParams params=new LinearLayout.LayoutParams(-1,-2);
        params.bottomMargin=dp(6);
        list.addView(entry(host,name,detail,selected,local,action),params);
    }

    @Override protected void onMeasure(int width,int height) {
        int w=MeasureSpec.getSize(width);
        LayoutParams params=(LayoutParams)panel.getLayoutParams();
        params.width=Math.max(1,Math.min(dp(356),w-dp(42)));
        super.onMeasure(width,height);
    }

    @Override protected void onSizeChanged(int w,int h,int oldW,int oldH) {
        position(progress);
        // Leave the rest of the edge available for Android's Back gesture.
        if(Build.VERSION.SDK_INT>=29)
            setSystemGestureExclusionRects(Collections.singletonList(
                    new Rect(0,h/2-dp(94),dp(24),h/2+dp(94))));
    }

    private void position(float value) {
        progress=value;
        shade.setAlpha(value);
        panel.setTranslationX((value-1)*panel.getLayoutParams().width);
        int visibility=value==0?INVISIBLE:VISIBLE;
        panel.setVisibility(visibility);
        shade.setVisibility(visibility);
        content.setImportantForAccessibility(value==0?IMPORTANT_FOR_ACCESSIBILITY_AUTO:
                IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS);
    }

    void show() {
        refresh.run();
        settle(true);
    }

    boolean close() {
        if(!open && progress==0) return false;
        settle(false);
        return true;
    }

    private void settle(boolean target) {
        open=target;
        dragging=candidate=false;
        if(animation!=null) animation.cancel();
        animation=ValueAnimator.ofFloat(progress,target?1:0);
        animation.setDuration(210);
        animation.setInterpolator(new android.view.animation.DecelerateInterpolator());
        animation.addUpdateListener(a->position((float)a.getAnimatedValue()));
        animation.start();
    }

    @Override public boolean onInterceptTouchEvent(MotionEvent e) {
        if(e.getActionMasked()==MotionEvent.ACTION_DOWN) {
            startX=e.getX();
            startY=e.getY();
            candidate=open || (startX<=dp(36) && startY<getHeight()-dp(60));
        } else if(e.getPointerCount()!=1) candidate=false;
        else if(candidate && e.getActionMasked()==MotionEvent.ACTION_MOVE) {
            float dx=e.getX()-startX,dy=Math.abs(e.getY()-startY);
            if(dy>slop && dy>=Math.abs(dx)) candidate=false;
            else if((open?-dx:dx)>Math.max(slop,dy*1.5f)) {
                if(animation!=null) animation.cancel();
                if(!open) refresh.run();
                origin=progress;
                dragging=true;
                return true;
            }
        }
        return false;
    }

    @Override public boolean onTouchEvent(MotionEvent e) {
        if(!dragging) return true;
        float dx=e.getX()-startX;
        switch(e.getActionMasked()) {
            case MotionEvent.ACTION_MOVE:
                position(Math.max(0,Math.min(1,origin+dx/panel.getWidth())));
                break;
            case MotionEvent.ACTION_UP:
                settle(open?dx>-dp(52):dx>dp(52));
                break;
            case MotionEvent.ACTION_CANCEL:
            case MotionEvent.ACTION_POINTER_DOWN:
                settle(open);
        }
        return true;
    }
}

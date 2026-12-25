package dev.jeg.mobile;

import android.animation.ValueAnimator;
import android.graphics.Rect;
import android.os.Build;
import android.view.*;
import android.widget.*;
import java.util.Collections;

/** Shared edge gesture, scrim and Back behavior for workspace panels. */
class SlidingDrawer extends FrameLayout {
    final Workbench host;
    final LinearLayout panel;
    private final View content, shade;
    private final Runnable refresh;
    private final int slop;
    private float startX,startY,progress,origin;
    private boolean candidate,dragging,open;
    private ValueAnimator animation;

    SlidingDrawer(Workbench host,View content,Runnable refresh) {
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
        addView(panel,new LayoutParams(dp(356),-1,Gravity.LEFT));
        position(0);
    }

    final int dp(int n) { return host.dp(n); }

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

package dev.jeg.mobile;

import android.animation.*;
import android.app.Activity;
import android.graphics.*;
import android.graphics.drawable.Drawable;
import android.view.*;
import android.view.animation.LinearInterpolator;

final class LaunchPaw extends View {
    // Pivots in the shared 240-unit viewport of the five logo.svg paths.
    private static final int[] PARTS={R.drawable.paw_pad,R.drawable.paw_left,
        R.drawable.paw_inner_left,R.drawable.paw_inner_right,R.drawable.paw_right};
    private static final float[] X={116,33,79,151,199}, Y={186,124,81,81,124};
    private final Drawable[] parts=new Drawable[PARTS.length];
    private final Path wave=new Path();
    private final ValueAnimator clock=ValueAnimator.ofFloat(0,1250);
    private float time;

    static void show(Activity host) {
        if(!ValueAnimator.areAnimatorsEnabled()) return;
        ViewGroup root=host.findViewById(android.R.id.content);
        LaunchPaw paw=new LaunchPaw(host);
        root.addView(paw,ViewGroup.LayoutParams.MATCH_PARENT,ViewGroup.LayoutParams.MATCH_PARENT);
        paw.clock.addListener(new AnimatorListenerAdapter() {
            @Override public void onAnimationEnd(Animator animation) {
                if(paw.getParent()==root) root.removeView(paw);
            }
        });
        paw.post(()->{ if(paw.isAttachedToWindow()) paw.clock.start(); });
    }

    private LaunchPaw(Activity host) {
        super(host);
        setClickable(true);
        setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
        for(int i=0;i<parts.length;i++) {
            parts[i]=host.getDrawable(PARTS[i]).mutate();
            parts[i].setBounds(0,0,240,240);
        }
        clock.setDuration(1250);
        clock.setInterpolator(new LinearInterpolator());
        clock.addUpdateListener(a->{
            time=(float)a.getAnimatedValue();
            setAlpha(1-progress(1090,160));
            invalidate();
        });
    }

    @Override protected void onDetachedFromWindow() {
        clock.removeAllListeners();
        clock.cancel();
        super.onDetachedFromWindow();
    }

    private float progress(int start,int duration) {
        return Math.min(1,Math.max(0,(time-start)/duration));
    }

    @Override protected void onDraw(Canvas canvas) {
        float cx=getWidth()/2f, cy=getHeight()/2f;
        float unit=Math.min(140*getResources().getDisplayMetrics().density,
            Math.min(cx,cy)*0.8f)/240;
        canvas.drawColor(Color.WHITE);
        canvas.save();
        canvas.translate(cx,cy);
        canvas.scale(unit,unit);
        canvas.translate(-116.5f,-133);
        float t=progress(520,360);
        if(t<1) drawPaw(canvas,Color.BLACK);
        if(t>0) {
            // The wave starts inside the heel and reaches the farthest corner.
            wave.rewind();
            float radius=(float)Math.hypot(cx/unit,cy/unit+53);
            wave.addCircle(116.5f,186,radius*t*t,Path.Direction.CW);
            canvas.clipPath(wave);
            canvas.drawColor(Color.BLACK);
            drawPaw(canvas,Color.WHITE);
        }
        canvas.restore();
    }

    private void drawPaw(Canvas canvas,int color) {
        for(int i=0;i<parts.length;i++) {
            float t=progress(i*62,260);
            if(t==0) continue;
            float u=t-1;
            float scale=1+u*u*(2.65f*u+1.65f);
            canvas.save();
            canvas.translate(0,22*u*u);
            canvas.scale(scale,scale,X[i],Y[i]);
            parts[i].setTint(color);
            parts[i].draw(canvas);
            canvas.restore();
        }
    }
}

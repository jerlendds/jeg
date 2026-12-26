package dev.jeg.mobile;

import android.animation.ValueAnimator;
import android.graphics.*;
import android.os.SystemClock;
import android.view.View;

/** A cached glyph layer with an independently animated face, in a 200-unit square. */
final class AgentAvatar extends View {
    static final String[] MOODS={"Calm","Happy","Sleepy","Focused"};
    static final String[] ACTIONS={"Blink","Hop","Spin"};
    private final PathEffect dots=new DashPathEffect(new float[]{1,3},0);
    private final Paint p=new Paint(Paint.ANTI_ALIAS_FLAG|Paint.FILTER_BITMAP_FLAG);
    private final RectF bounds=new RectF(0,0,200,200);
    private final int[] location=new int[2];
    private Bitmap layer;
    private int hue,mood,action=-1;
    private long started;
    private float dx,dy;
    private int tint;
    private ColorFilter color;

    AgentAvatar(Workbench host) {
        super(host);
    }

    void configure(int hue,int mood) {
        if((this.hue==-2)!=(hue==-2)) layer=null;
        this.hue=hue;
        this.mood=mood;
        tint=hue==-1?Color.WHITE:hue==-2?0xffa2eaff:Color.HSVToColor(new float[]{hue,.65f,1});
        color=hue<0?null:new PorterDuffColorFilter(tint,PorterDuff.Mode.MULTIPLY);
        setContentDescription("Orbit, "+MOODS[mood]+". Customize agent avatar");
        invalidate();
    }

    void look(float x,float y) {
        getLocationOnScreen(location);
        float a=x-location[0]-getWidth()/2f,b=y-location[1]-getHeight()/2f;
        float length=Math.max(getWidth()*.25f,(float)Math.hypot(a,b));
        if(length>0) { dx=a/length; dy=b/length; invalidate(); }
    }

    void play(int index) {
        action=index;
        started=SystemClock.uptimeMillis();
        invalidate();
    }

    private void oval(Canvas c,float x,float y,float w,float h) {
        c.drawOval(x-w,y-h,x+w,y+h,p);
    }

    private void polygon(Canvas c,float... points) {
        Path path=new Path();
        path.moveTo(points[0],points[1]);
        for(int i=2;i<points.length;i+=2) path.lineTo(points[i],points[i+1]);
        path.close();
        c.drawPath(path,p);
    }

    private void stroke(float width) {
        p.setStyle(Paint.Style.STROKE);
        p.setStrokeWidth(width);
        p.setStrokeCap(Paint.Cap.ROUND);
    }

    private void silhouette(Canvas c) {
        c.drawRoundRect(33,42,167,121,35,35,p);
        c.drawRoundRect(64,125,136,172,22,22,p);
        c.drawRoundRect(94,24,106,47,5,5,p);
        oval(c,100,21,9,9);
        oval(c,48,143,11,18); oval(c,152,143,11,18);
        polygon(c,87,175,113,175,100,194);
    }

    private Bitmap glyphs() {
        // Rasterize geometry for sampling only. Never composite the mask into the avatar.
        Bitmap mask=Bitmap.createBitmap(200,200,Bitmap.Config.ARGB_8888);
        Canvas c=new Canvas(mask);
        p.setColor(Color.WHITE);
        silhouette(c);
        p.setXfermode(new PorterDuffXfermode(PorterDuff.Mode.CLEAR));
        c.drawRoundRect(44,60,156,110,25,25,p);
        p.setXfermode(null);
        int[] pixels=new int[200*200];
        mask.getPixels(pixels,0,200,0,0,200,200);
        mask.recycle();

        boolean compact=Math.min(getWidth(),getHeight())<getResources().getDisplayMetrics().density*90;
        int size=compact?300:600;
        Bitmap result=Bitmap.createBitmap(size,size,Bitmap.Config.ARGB_8888);
        Canvas glyphs=new Canvas(result);
        glyphs.scale(size/200f,size/200f);
        Paint text=new Paint(Paint.ANTI_ALIAS_FLAG|Paint.SUBPIXEL_TEXT_FLAG);
        text.setTypeface(Typeface.create(Typeface.MONOSPACE,Typeface.BOLD));
        text.setTextAlign(Paint.Align.CENTER);
        text.setTextSize(compact?7:3.5f);
        text.setColor(Color.WHITE);
        if(hue==-2) text.setShader(new LinearGradient(24,148,177,50,
                new int[]{0xff65e6ed,0xff91caff,0xffc6abff,0xffff96b8,0xffffdebb},
                null,Shader.TileMode.CLAMP));
        char[] symbol=new char[1];
        AsciiSurface.render(pixels,compact,(x,row,ch,alpha)->{
            symbol[0]=ch;
            text.setAlpha(alpha);
            glyphs.drawText(symbol,0,1,x,row+(compact?2:1),text);
        });
        return result;
    }

    @Override protected void onSizeChanged(int w,int h,int oldW,int oldH) {
        layer=null;
    }

    private void eye(Canvas c,float x,float y,float r,float open) {
        c.save();
        c.translate(x,y);
        c.scale(1,open);
        stroke(r*.12f);
        p.setColor(Color.WHITE);
        p.setPathEffect(dots);
        oval(c,0,0,r,r);
        c.translate(dx*r*.32f,dy*r*.32f);
        p.setColor(tint);
        p.setStrokeWidth(r*.18f);
        oval(c,0,0,r*.55f,r*.55f);
        p.setPathEffect(null);
        p.setStyle(Paint.Style.FILL);
        p.setColor(Color.WHITE);
        oval(c,-r*.2f,-r*.24f,r*.14f,r*.14f);
        c.restore();
    }

    @Override protected void onDraw(Canvas c) {
        if(layer==null) layer=glyphs();
        float scale=Math.min(getWidth(),getHeight())/200f;
        c.translate(getWidth()/2f,getHeight()/2f);
        c.scale(scale,scale);
        boolean motion=ValueAnimator.areAnimatorsEnabled();
        long now=SystemClock.uptimeMillis();
        float t=(now-started)/800f;
        if(t>=1 || !motion) action=-1;
        if(action==2) c.rotate(360*t*t*(3-2*t));
        if(action==1) c.translate(0,-19*(float)Math.sin(Math.PI*t));
        else if(motion) c.translate(0,3*(float)Math.sin(now*.002));
        c.translate(-100,-100);
        float blink=motion?Math.min(1,Math.abs(now%3900-180)/95f):1;
        if(action==0) blink=Math.min(blink,Math.abs(t-.35f)*5);
        float open=Math.max(.045f,blink*(mood==2?.35f:mood==3?.7f:1));
        p.setColorFilter(color);
        c.drawBitmap(layer,null,bounds,p);
        p.setColorFilter(null);
        eye(c,73,84,14,open);
        eye(c,127,84,14,open);
        p.setColor(tint);
        stroke(3);
        c.drawArc(90,87,110,101,mood==1?5:40,mood==1?170:100,false,p);
        p.setStyle(Paint.Style.FILL);
        if(motion && isShown() && getWindowVisibility()==VISIBLE)
            postInvalidateDelayed(action>=0?20:65);
    }
}

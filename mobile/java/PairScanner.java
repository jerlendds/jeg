package dev.jeg.mobile;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Color;
import android.graphics.ImageFormat;
import android.hardware.Camera;
import android.os.Bundle;
import android.view.*;
import android.widget.*;
import com.google.zxing.*;
import com.google.zxing.common.HybridBinarizer;
import com.google.zxing.qrcode.QRCodeReader;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Single-purpose rear camera preview. Frames stay in memory and are discarded after decoding. */
@SuppressWarnings("deprecation")
public final class PairScanner extends Activity implements SurfaceHolder.Callback {
    private final ExecutorService decoder=Executors.newSingleThreadExecutor();
    private Camera camera;
    private SurfaceHolder holder;
    private SurfaceView preview;
    private boolean resumed;
    private TextView hint;
    private Appearance appearance;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        FrameLayout body=new FrameLayout(this);
        body.setBackgroundColor(Color.BLACK);
        preview=new SurfaceView(this);
        body.addView(preview);
        preview.getHolder().addCallback(this);
        hint=new TextView(this);
        hint.setText("Scan the QR code shown by Jeg on your computer");
        hint.setGravity(Gravity.CENTER);
        hint.setTextSize(17);
        hint.setPadding(18,42,18,42);
        body.addView(hint,new FrameLayout.LayoutParams(-1,-2,Gravity.TOP));
        Button cancel=new Button(this);
        cancel.setText("Cancel");
        cancel.setOnClickListener(v->finish());
        body.addView(cancel,new FrameLayout.LayoutParams(-1,-2,Gravity.BOTTOM));
        setContentView(body);
        appearance=new Appearance(this,p->{
            hint.setTextColor(p.get("foreground"));
            hint.setBackgroundColor((p.get("chrome") & 0xffffff) | 0xe0000000);
            cancel.setBackgroundColor(p.get("raised"));
            cancel.setTextColor(p.get("foreground"));
        });
    }

    @Override protected void onResume(){super.onResume();resumed=true;start();}
    @Override protected void onPause(){resumed=false;stop();super.onPause();}
    @Override protected void onDestroy(){appearance.close();decoder.shutdownNow();super.onDestroy();}
    public void surfaceCreated(SurfaceHolder surface){holder=surface;start();}
    public void surfaceChanged(SurfaceHolder h,int format,int width,int height){}
    public void surfaceDestroyed(SurfaceHolder h){holder=null;stop();}

    private void stop() {
        Camera c=camera; camera=null;
        if(c!=null){ c.setPreviewCallback(null); c.release(); }
    }
    private void start(){
        if (!resumed || holder==null || camera!=null) return;
        try {
            int index=0;
            Camera.CameraInfo info=new Camera.CameraInfo();
            for(;index<Camera.getNumberOfCameras();index++){
                Camera.getCameraInfo(index,info);
                if(info.facing==Camera.CameraInfo.CAMERA_FACING_BACK) break;
            }
            if(index==Camera.getNumberOfCameras()) throw new IllegalStateException("No rear camera");
            camera=Camera.open(index);
            Camera.Parameters p=camera.getParameters();
            p.setPreviewFormat(ImageFormat.NV21);
            Camera.Size chosen=null;
            for(Camera.Size size:p.getSupportedPreviewSizes()) {
                if (size.width<=1280 && (chosen==null || size.width>chosen.width)) chosen=size;
            }
            if(chosen!=null) p.setPreviewSize(chosen.width,chosen.height);
            if(p.getSupportedFocusModes().contains(Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE))
                p.setFocusMode(Camera.Parameters.FOCUS_MODE_CONTINUOUS_PICTURE);
            camera.setParameters(p);
            int angle=(info.orientation-getWindowManager().getDefaultDisplay().getRotation()*90+360)%360;
            camera.setDisplayOrientation(angle);
            Camera.Size frame=camera.getParameters().getPreviewSize();
            int w=angle%180==0?frame.width:frame.height, h=angle%180==0?frame.height:frame.width;
            float scale=Math.min(preview.getWidth()/(float)w,preview.getHeight()/(float)h);
            if(scale>0) preview.setLayoutParams(new FrameLayout.LayoutParams(Math.round(w*scale),Math.round(h*scale),Gravity.CENTER));
            camera.setPreviewDisplay(holder);
            camera.startPreview();
            camera.setOneShotPreviewCallback(this::frame);
        } catch(Exception e) {
            stop();
            hint.setText("Camera unavailable. Check camera access or paste the pairing code instead.");
        }
    }

    private void frame(byte[] bytes,Camera source) {
        if(source!=camera || bytes==null) return;
        Camera.Size size=source.getParameters().getPreviewSize();
        decoder.execute(()->{
            String decoded=null;
            try {
                LuminanceSource image=new PlanarYUVLuminanceSource(bytes,size.width,size.height,
                        0,0,size.width,size.height,false);
                decoded=new QRCodeReader().decode(new BinaryBitmap(new HybridBinarizer(image))).getText();
            } catch(ReaderException ignored) { /* Look at the next frame. */ }
            String value=decoded;
            runOnUiThread(()->{
                if(camera!=source || !resumed) return;
                if(value!=null && value.startsWith("JEG1|")) {
                    setResult(RESULT_OK,new Intent().putExtra("pair",value));
                    finish();
                } else {
                    if(value!=null) hint.setText("Open “jeg: pair mobile device” on your computer to show a Jeg QR code.");
                    source.setOneShotPreviewCallback(this::frame);
                }
            });
        });
    }
}

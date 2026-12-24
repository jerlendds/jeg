package dev.jeg.mobile;

import android.content.ContentResolver;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.net.Uri;
import java.io.*;
import java.nio.file.Files;

/** Normalize picker and clipboard data before sending it to the terminal host. */
final class TerminalImage {
    private static final int LIMIT=2*1024*1024;

    static String store(Workbench host,Remote remote,Uri uri) throws Exception {
        ContentResolver resolver=host.getContentResolver();
        BitmapFactory.Options options=new BitmapFactory.Options();
        options.inJustDecodeBounds=true;
        try(InputStream input=resolver.openInputStream(uri)) {
            BitmapFactory.decodeStream(input,null,options);
        }
        if(options.outWidth<=0 || options.outHeight<=0)
            throw new IOException("Cannot read this image. Try a PNG or JPEG.");
        int side=Math.max(options.outWidth,options.outHeight);
        options.inSampleSize=1;
        while(side/options.inSampleSize>2048) options.inSampleSize*=2;
        options.inJustDecodeBounds=false;
        Bitmap bitmap;
        try(InputStream input=resolver.openInputStream(uri)) {
            bitmap=BitmapFactory.decodeStream(input,null,options);
        }
        if(bitmap==null) throw new IOException("Cannot decode this image.");
        ByteArrayOutputStream out=new ByteArrayOutputStream();
        String extension="png";
        try {
            if(!bitmap.compress(Bitmap.CompressFormat.PNG,100,out))
                throw new IOException("Cannot encode this image.");
            if(out.size()>LIMIT) {
                extension="jpg";
                for(int quality:new int[]{90,75,55}) {
                    out.reset();
                    if(!bitmap.compress(Bitmap.CompressFormat.JPEG,quality,out))
                        throw new IOException("Cannot encode this image.");
                    if(out.size()<=LIMIT) break;
                }
            }
        } finally { bitmap.recycle(); }
        if(out.size()>LIMIT) throw new IOException("Image too large. Try a smaller crop.");
        if(remote!=null) {
            String path=remote.uploadImage(out.toByteArray(),extension);
            if(!path.matches("/tmp/jeg-image-[a-zA-Z0-9_-]+(/image)?[.]"+extension))
                throw new IOException("Unexpected image path from host.");
            return path;
        }
        File file=File.createTempFile("jeg-image-","."+extension,host.getCacheDir());
        try(OutputStream stream=Files.newOutputStream(file.toPath())) {
            out.writeTo(stream);
        } catch(IOException e) {
            file.delete();
            throw e;
        }
        return file.getAbsolutePath();
    }
}

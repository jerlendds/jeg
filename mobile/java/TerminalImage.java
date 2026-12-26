package dev.jeg.mobile;

import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.net.Uri;
import java.io.*;
import java.nio.file.Files;

/** Normalize picker and clipboard data before sending it to the terminal host. */
final class TerminalImage {
    private static final int LIMIT=2*1024*1024;

    static final class Unavailable extends IOException {
        Unavailable(Throwable cause) { super("Image provider unavailable",cause); }
    }

    private static InputStream open(Workbench host,Uri uri) throws IOException {
        try {
            InputStream input=host.getContentResolver().openInputStream(uri);
            if(input==null) throw new Unavailable(null);
            return input;
        } catch(FileNotFoundException | SecurityException error) {
            throw new Unavailable(error);
        }
    }

    record Encoded(byte[] bytes,String extension) {}

    static Encoded encode(Workbench host,Uri uri) throws IOException {
        // Some keyboards serve a screenshot through a one-shot pipe. Read
        // the grant once and do both decoder passes against a private file.
        File source=File.createTempFile("paste-",".tmp",host.getCacheDir());
        Bitmap bitmap;
        try {
            try(InputStream input=open(host,uri);
                    OutputStream file=new FileOutputStream(source)) {
                byte[] buffer=new byte[32768];
                int total=0;
                for(int n;(n=input.read(buffer))!=-1;) {
                    total+=n;
                    if(total>64*1024*1024) throw new IOException("Source image exceeds 64 MiB.");
                    file.write(buffer,0,n);
                }
            }
            bitmap=decode(source);
        } finally { source.delete(); }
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
        return new Encoded(out.toByteArray(),extension);
    }

    static String store(Workbench host,Remote remote,Uri uri) throws Exception {
        Encoded image=encode(host,uri);
        String extension=image.extension();
        if(remote!=null) {
            String path=remote.uploadImage(image.bytes(),extension);
            if(!path.matches("/tmp/jeg-image-[a-zA-Z0-9_-]+(/image)?[.]"+extension))
                throw new IOException("Unexpected image path from host.");
            return path;
        }
        File file=File.createTempFile("jeg-image-","."+extension,host.getCacheDir());
        try(OutputStream stream=Files.newOutputStream(file.toPath())) {
            stream.write(image.bytes());
        } catch(IOException e) {
            file.delete();
            throw e;
        }
        return file.getAbsolutePath();
    }

    private static Bitmap decode(File source) throws IOException {
        BitmapFactory.Options options=new BitmapFactory.Options();
        options.inJustDecodeBounds=true;
        BitmapFactory.decodeFile(source.getPath(),options);
        if(options.outWidth<=0 || options.outHeight<=0)
            throw new IOException("Cannot read this image. Try a PNG or JPEG.");
        int side=Math.max(options.outWidth,options.outHeight);
        options.inSampleSize=1;
        while(side>2048L*options.inSampleSize) options.inSampleSize*=2;
        options.inJustDecodeBounds=false;
        return BitmapFactory.decodeFile(source.getPath(),options);
    }
}

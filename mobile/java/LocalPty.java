package com.termux.terminal;

import android.os.ParcelFileDescriptor;
import java.io.*;
import java.util.Arrays;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** A local Android shell attached to a real controlling PTY, under the app UID. */
public final class LocalPty implements Closeable {
    public interface Listener {
        void output(byte[] bytes) throws InterruptedException;
        void finished(int status);
        void failed(IOException error);
    }

    private final Listener listener;
    private final ParcelFileDescriptor master;
    private final OutputStream output;
    private final ExecutorService writer = Executors.newSingleThreadExecutor();
    private volatile boolean closed;
    public final int shellPid;

    public LocalPty(File home, File tmp, int columns, int rows, int width, int height,
                    Listener listener) throws IOException {
        this.listener = listener;
        String path = System.getenv("PATH");
        String[] env = {
            "HOME=" + home, "TMPDIR=" + tmp, "PATH=" + (path == null ? "/system/bin" : path),
            "SHELL=/system/bin/sh", "ANDROID_ROOT=/system", "ANDROID_DATA=/data",
            "TERM=xterm-256color", "COLORTERM=truecolor", "LANG=en_US.UTF-8", "PS1=android:$PWD $ "
        };
        int[] pid = new int[1];
        int fd = JNI.createSubprocess("/system/bin/sh", home.toString(), new String[]{"sh", "-i"},
                env, pid, rows, columns, width, height);
        if (fd < 0 || pid[0] < 1) throw new IOException("Android could not open a local PTY");
        shellPid=pid[0];
        master = ParcelFileDescriptor.adoptFd(fd);
        output = new ParcelFileDescriptor.AutoCloseOutputStream(master);
        ParcelFileDescriptor input;
        try {
            input = master.dup();
        } catch (IOException error) {
            close();
            new Thread(() -> JNI.waitFor(pid[0]), "local-pty-reap").start();
            throw error;
        }
        reader = input;
        new Thread(() -> read(input), "local-pty-read").start();
        new Thread(() -> {
            int status = JNI.waitFor(pid[0]);
            if (!closed) {
                close();
                listener.finished(status);
            }
        }, "local-pty-wait").start();
    }

    private ParcelFileDescriptor reader;
    private void read(ParcelFileDescriptor input) {
        try (InputStream in = new ParcelFileDescriptor.AutoCloseInputStream(input)) {
            byte[] buf = new byte[16384];
            while (!closed) {
                int n = in.read(buf);
                if (n < 0) return;
                listener.output(Arrays.copyOf(buf, n));
            }
        } catch (InterruptedException interrupted) {
            Thread.currentThread().interrupt();
        } catch (IOException end) {
            // Linux masters report EIO when the last slave closes.
            if (!closed && !(end.getCause() instanceof android.system.ErrnoException err
                    && err.errno == android.system.OsConstants.EIO)) listener.failed(end);
        }
    }

    public synchronized void resize(int cols, int rows, int width, int height) {
        if (!closed) JNI.setPtyWindowSize(master.getFd(), rows, cols, width, height);
    }

    public synchronized void write(byte[] data, Runnable done) {
        if (closed) return;
        writer.execute(() -> {
            try {
                output.write(data);
            } catch (IOException e) {
                if (!closed) listener.failed(e);
            } finally {
                done.run();
            }
        });
    }

    @Override public synchronized void close() {
        if (closed) return;
        closed = true;
        writer.shutdownNow();
        try { output.close(); } catch (IOException ignored) {}
        if (reader != null) {
            try { reader.close(); } catch (IOException ignored) {}
        }
    }
}

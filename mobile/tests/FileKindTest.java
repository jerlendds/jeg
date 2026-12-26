package dev.jeg.mobile;

public class FileKindTest {
    public static void main(String[] args) {
        assert FileKind.of("photos.jpg/")==FileKind.FOLDERS;
        assert FileKind.of(".git/")==FileKind.FOLDERS;
        assert FileKind.of("Makefile")==FileKind.CODE;
        assert FileKind.of("app.spec.ts")==FileKind.CODE;
        assert FileKind.of("Notes 2026.MD")==FileKind.DOCS;
        assert FileKind.of("PICTURE.JpG")==FileKind.IMAGES;
        assert FileKind.of("song.mp3")==FileKind.AUDIO;
        assert FileKind.of("clip.webm")==FileKind.VIDEO;
        assert FileKind.of("LICENSE")==FileKind.OTHER;
        assert FileKind.of("folder.zip")==FileKind.OTHER;
    }
}

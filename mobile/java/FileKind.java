package dev.jeg.mobile;

import java.util.Locale;

enum FileKind {
    ALL("All","accent"), FOLDERS("Folders","accent"), CODE("Code","syntax.keyword"),
    DOCS("Docs","syntax.string"), IMAGES("Images","syntax.number"), AUDIO("Audio","syntax.function"),
    VIDEO("Video","syntax.type"), OTHER("Other","muted");

    final String label,role;

    FileKind(String label,String role) {
        this.label=label;
        this.role=role;
    }

    static FileKind of(String name) {
        if(name.endsWith("/")) return FOLDERS;
        String lower=name.toLowerCase(Locale.ROOT);
        if(lower.equals("makefile") || lower.equals("dockerfile")) return CODE;
        int dot=lower.lastIndexOf('.');
        if(dot<0) return OTHER;
        return switch(lower.substring(dot+1)) {
            case "rs","py","sh","bash","js","jsx","ts","tsx","java","kt","swift","go",
                 "c","h","cpp","hpp","cs","rb","php","lua","css","html","vue","sql","xml",
                 "json","yaml","yml","toml","gradle","kts","dart","zig","svelte" -> CODE;
            case "txt","md","rst","log","pdf","doc","docx","odt","xls","xlsx","csv","rtf" -> DOCS;
            case "png","jpg","jpeg","gif","webp","svg","heic","bmp","avif","tiff" -> IMAGES;
            case "wav","mp3","m4a","flac","aac","ogg","opus" -> AUDIO;
            case "mp4","mkv","mov","avi","webm","m4v" -> VIDEO;
            default -> OTHER;
        };
    }
}

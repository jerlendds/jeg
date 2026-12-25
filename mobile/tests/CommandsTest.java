package dev.jeg.mobile;

import java.nio.file.*;

public final class CommandsTest {
    public static void main(String[] args) throws Exception {
        Path dir=Files.createTempDirectory("palette");
        try {
            Commands actions=new Commands();
            actions.loadHistory(dir);
            actions.add("Alpha","",()->{});
            actions.add("Beta","alpha",()->{});
            actions.add("Gamma","",()->{});
            assert actions.search("").get(0).title.equals("Alpha");
            actions.used(actions.search("beta").get(0));
            actions.used(actions.search("gamma").get(0));
            actions.loadHistory(dir);
            assert actions.search("").get(0).title.equals("Gamma");
            assert actions.search("alpha").get(0).title.equals("Beta");
            assert actions.search("alpha").size()==2;
            actions.used(actions.search("beta").get(0));
            assert actions.search("").get(0).title.equals("Beta");
            assert Files.readAllLines(dir.resolve("command-history")).size()==2;
        } finally {
            Files.deleteIfExists(dir.resolve("command-history"));
            Files.delete(dir);
        }
    }
}

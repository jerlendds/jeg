package dev.jeg.mobile;

public class LiveTranscriptTest {
    public static void main(String[] args) {
        var rows=LiveTranscript.parse("› Show active agents\n  in terminal\n\n• Updated the drawer.\n\n  • Added a section\n\n› Ask Codex to do anything\nGPT-6.3 · ~/Projects/jeg\n← for agents · ? for shortcuts");
        assert rows.size()==2;
        assert rows.get(0).title().equals("You");
        assert rows.get(0).body().contains("in terminal");
        assert rows.get(1).title().equals("Agent");
        assert rows.get(1).body().endsWith("Added a section");
        assert LiveTranscript.parse("❯ Test\n⏺ Running").size()==2;
        assert LiveTranscript.parse("  ").isEmpty();
        var raw=LiveTranscript.parse("output\n  indented\n\nnext");
        assert raw.size()==1 && raw.get(0).title().equals("Terminal");
        assert raw.get(0).body().equals("output\n  indented\n\nnext");
    }
}

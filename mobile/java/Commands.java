package dev.jeg.mobile;

import java.util.*;
import java.util.function.Consumer;

/** The actions for one screen. A search can only select a registered action. */
final class Commands {
    static final class Entry {
        final String title;
        final Runnable run;
        private final String label, keywords;
        Entry(String title,String keywords,Runnable run) {
            this.title=title;
            this.label=title.toLowerCase(Locale.ROOT);
            this.keywords=keywords.toLowerCase(Locale.ROOT);
            this.run=run;
        }

        private int rank(String query,String[] words) {
            if(label.startsWith(query)) return 0;
            if(label.contains(query)) return 1;
            int rank=2;
            for(String word:words) {
                if(label.contains(word)) continue;
                if(!keywords.contains(word)) return -1;
                rank=3;
            }
            return rank;
        }
    }

    private final List<Entry> entries=new ArrayList<>();
    // SourceEditor supplies its normal save-in-progress and discard checks.
    Consumer<Runnable> beforeLeave=Runnable::run;

    void add(String title,String keywords,Runnable run) {
        entries.add(new Entry(title,keywords,run));
    }

    void navigate(String title,String keywords,Runnable run) {
        add(title,keywords,()->beforeLeave.accept(run));
    }

    List<Entry> search(String text) {
        String query=text.trim().toLowerCase(Locale.ROOT);
        String[] words=query.split("\\s+");
        List<Entry> matches=new ArrayList<>();
        for(Entry entry:entries) if(entry.rank(query,words)>=0) matches.add(entry);
        matches.sort(Comparator.comparingInt((Entry e)->e.rank(query,words)).thenComparing(e->e.label));
        return matches;
    }
}

package dev.jeg.mobile;

import android.graphics.Typeface;
import android.text.TextUtils;
import android.view.*;
import android.widget.*;
import dev.jeg.mobile.ThemeFiles.Palette;

/** Slides over the existing grid without resizing the PTY or changing pages. */
final class TerminalDrawer extends SlidingDrawer {
    private final LinearLayout list;

    TerminalDrawer(Workbench host,View content,Runnable refresh,Runnable settings,Runnable create) {
        super(host,content,refresh);
        panel.setPadding(dp(14),dp(12),dp(14),dp(12));
        LinearLayout bar=host.row();
        bar.setGravity(Gravity.CENTER_VERTICAL);
        TextView title=host.label("Terminals","foreground");
        title.setTextSize(23);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        title.setLetterSpacing(-.03f);
        host.fill(bar,title);
        if(host.daemon!=null) bar.addView(host.icon(R.drawable.retry,"Refresh terminals",refresh));
        bar.addView(host.icon(R.drawable.clear,"Close terminals",this::close));
        panel.addView(bar);
        ScrollView scroll=new ScrollView(host);
        list=host.column();
        scroll.addView(list);
        host.fill(panel,scroll);
        if(create!=null) panel.addView(host.primary("+  New terminal",create),-1,-2);
        panel.addView(host.button(host.daemon==null?"Connect a computer":"Connections",settings),-1,-2);
        host.style(p->{
            panel.setBackgroundColor(p.get("chrome"));
            if(panel.isShown()) refresh.run();
        });
    }


    private boolean expanded=true;
    private LinearLayout group;

    void reset() { list.removeAllViews(); group=null; }

    void agents(int count) {
        TextView toggle=new TextView(host);
        toggle.setTypeface(Typeface.DEFAULT_BOLD);
        toggle.setTextSize(16);
        toggle.setTextColor(host.appearance.active.get("accent"));
        toggle.setGravity(Gravity.CENTER_VERTICAL);
        toggle.setMinHeight(dp(48));
        toggle.setPadding(dp(10),0,dp(10),0);
        LinearLayout entries=host.column();
        Runnable render=()->{
            String label="Working agents ("+count+")";
            toggle.setText((expanded?"▾  ":"▸  ")+label);
            toggle.setContentDescription((expanded?"Collapse ":"Expand ")+label);
            entries.setVisibility(expanded?VISIBLE:GONE);
        };
        toggle.setFocusable(true);
        toggle.setOnClickListener(v->{ expanded=!expanded; render.run(); });
        render.run();
        list.addView(toggle,-1,-2);
        list.addView(entries,-1,-2);
        group=entries;
    }

    void endAgents() { group=null; }

    void caption(String text) {
        TextView label=new TextView(host);
        label.setText(text);
        label.setTextColor(host.appearance.active.get("muted"));
        label.setTextSize(13);
        label.setPadding(dp(10),dp(16),dp(10),dp(7));
        list.addView(label);
    }

    static View entry(Workbench host,String name,String detail,boolean selected,boolean local,Runnable action) {
        Palette p=host.appearance.active;
        LinearLayout row=host.row();
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(host.dp(12),host.dp(12),host.dp(12),host.dp(12));
        host.touch(row,p.get(selected?"selected":"surface"),p.get("accent"));
        ImageView icon=new ImageView(host);
        icon.setImageResource(local?R.drawable.terminal:R.drawable.sessions);
        icon.setColorFilter(p.get(selected?"accent":"muted"));
        row.addView(icon);
        LinearLayout lines=host.column();
        lines.setPadding(host.dp(12),0,host.dp(6),0);
        host.fill(row,lines);
        for(int i=0;i<2;i++) {
            TextView text=new TextView(host);
            text.setSingleLine();
            text.setEllipsize(i==0?TextUtils.TruncateAt.END:TextUtils.TruncateAt.MIDDLE);
            text.setText(i==0?name:detail);
            text.setTextColor(p.get(i==0?(selected?"accent":"foreground"):"muted"));
            text.setTextSize(i==0?16:12);
            text.setTypeface(i==0?Typeface.DEFAULT_BOLD:Typeface.MONOSPACE);
            lines.addView(text,-1,-2);
        }
        if(selected) {
            TextView mark=new TextView(host);
            mark.setText("✓");
            mark.setTextSize(19);
            mark.setTextColor(p.get("accent"));
            row.addView(mark);
        }
        row.setSelected(selected);
        row.setFocusable(true);
        row.setOnClickListener(v->action.run());
        return row;
    }

    void add(String name,String detail,boolean selected,boolean local,Runnable action) {
        LinearLayout.LayoutParams params=new LinearLayout.LayoutParams(-1,-2);
        params.bottomMargin=dp(6);
        (group==null?list:group).addView(entry(host,name,detail,selected,local,action),params);
    }
}

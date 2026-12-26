package dev.jeg.mobile;

import android.content.*;
import android.graphics.*;
import android.graphics.drawable.*;
import android.text.TextUtils;
import android.view.*;
import android.widget.*;
import java.time.LocalDate;
import java.time.format.*;
import java.util.*;

final class Launcher {
    private final Workbench host;
    private final MobileMods mods;
    private final LinearLayout content;
    private final TextView date,terminalSummary,modSummary,sync;
    private final Button[] links=new Button[4];
    private final TextView[] tabs=new TextView[3],days=new TextView[7],numbers=new TextView[7];
    private final View[] terminalBars=new View[7],modBars=new View[7];
    private final int[] shells=new int[7],modOpens=new int[7];
    private int filter;

    private static SharedPreferences counts(Context context) {
        return context.getSharedPreferences("launcher",Context.MODE_PRIVATE);
    }

    static void record(Context context,String kind) {
        SharedPreferences prefs=counts(context);
        String key=kind+LocalDate.now().toEpochDay();
        prefs.edit().putInt(key,prefs.getInt(key,0)+1).apply();
    }

    Launcher(Workbench host,LinearLayout body,MobileMods mods,boolean resume) {
        this.host=host;
        this.mods=mods;
        LinearLayout header=host.header;
        TextView title=text("Jeg",23,"foreground",true);
        title.setPadding(dp(8),0,0,0);
        host.fill(header,title);
        header.addView(tool(R.drawable.commands,"Command palette",host::showCommands));
        header.addView(tool(R.drawable.palette,"Appearance",host.appearance::show));

        ScrollView scroll=new ScrollView(host);
        content=host.column();
        content.setPadding(dp(18),dp(8),dp(18),dp(24));
        scroll.addView(content);
        host.fill(body,scroll);
        LinearLayout heading=host.row();
        heading.setGravity(Gravity.CENTER_VERTICAL);
        host.fill(heading,text("Activity",21,"foreground",true));
        date=text("",13,"muted",false);
        heading.addView(date);
        content.addView(heading);
        space(14);

        LinearLayout segments=host.row();
        host.style(p->segments.setBackground(host.surface(p.get("surface"),15)));
        segments.setPadding(dp(3),dp(3),dp(3),dp(3));
        String[] labels={"Overview","Terminals","Mods"};
        for(int i=0;i<tabs.length;i++) {
            int index=i;
            TextView tab=tabs[i]=text(labels[i],14,"muted",true);
            tab.setGravity(Gravity.CENTER);
            tab.setFocusable(true);
            tab.setOnClickListener(v->{filter=index;drawWeek();});
            host.fill(segments,tab);
        }
        content.addView(segments);
        space(12);
        LinearLayout activity=host.column();
        activity.setPadding(dp(12),dp(14),dp(12),dp(14));
        host.style(p->activity.setBackground(host.surface(p.get("surface"),18)));
        content.addView(activity);
        TextView period=text("Last 7 days",14,"foreground",true);
        period.setGravity(Gravity.CENTER);
        activity.addView(period);
        LinearLayout chart=host.row();
        chart.setGravity(Gravity.BOTTOM);
        chart.setPadding(0,dp(12),0,dp(10));
        activity.addView(chart,-1,-2);
        for(int i=0;i<7;i++) {
            LinearLayout day=host.column();
            day.setGravity(Gravity.CENTER_HORIZONTAL);
            host.fill(chart,day);
            TextView weekday=days[i]=text("",11,"muted",false);
            day.addView(weekday);
            TextView number=numbers[i]=text("",13,"foreground",true);
            number.setGravity(Gravity.CENTER);
            day.addView(number,dp(32),dp(32));
            if(i==6) host.style(p->{
                GradientDrawable today=host.surface(p.get("selected"),16);
                today.setStroke(dp(1),p.get("accent"));
                number.setBackground(today);
            });
            LinearLayout track=host.column();
            track.setGravity(Gravity.BOTTOM);
            LinearLayout.LayoutParams size=new LinearLayout.LayoutParams(dp(20),dp(78));
            size.topMargin=dp(10);
            day.addView(track,size);
            track.addView(modBars[i]=new View(host),-1,0);
            track.addView(terminalBars[i]=new View(host),-1,0);
        }
        LinearLayout legend=host.row();
        legend.setGravity(Gravity.CENTER);
        terminalSummary=text("",13,"muted",false);
        modSummary=text("",13,"muted",false);
        for(TextView label:new TextView[]{terminalSummary,modSummary}) {
            label.setCompoundDrawablePadding(dp(5));
            label.setPadding(dp(6),0,dp(6),0);
            legend.addView(label);
        }
        activity.addView(legend);
        host.style(p->drawWeek());

        boolean connected=host.daemon!=null;
        section(connected?host.hostName:"This device");
        if(resume) full(action("Resume terminal",R.drawable.terminal,true,host::terminal));
        if(connected) {
            full(action("Agent chat",R.drawable.chat,!resume,host::agents));
            pair(action("Android shell",R.drawable.terminal,false,()->host.chooseSession(null,null)),
                    action("Sessions",R.drawable.stack,false,host::sessions));
            pair(action("New terminal",R.drawable.sessions,false,host::chooseFolder),
                    action("Files",R.drawable.folder,false,host::browse));
        } else {
            full(action("Android shell",R.drawable.terminal,true,host::terminal));
            pair(action("LAN settings",R.drawable.sessions,false,host::settings),
                    action("SSH settings",R.drawable.locked,false,host::sshSettings));
        }

        section("Mobile mods");
        full(action("Code editor",R.drawable.mobile_code,false,mods::editor));
        sync=text("Connect to a computer to sync screens.",13,"muted",false);
        sync.setSingleLine(false);
        sync.setPadding(dp(4),dp(2),dp(4),dp(12));
        content.addView(sync);
        if(connected) {
            for(int i=0;i<links.length;i++) {
                Button b=links[i]=action("",R.drawable.run_view,false,()->{});
                b.setVisibility(View.GONE);
                b.setSingleLine();
                content.addView(b);
            }
            pair(action("All screens",R.drawable.stack,false,mods::show),
                    action("Sync now",R.drawable.retry,false,()->{
                        mods.start(host.daemon);
                        sync.setText(mods.status());
                    }));
        }
        pair(action("Edit view.js",R.drawable.pencil,false,host::editor),
                action("Preview",R.drawable.run_view,false,host::preview));

        LinearLayout nav=host.row();
        host.style(p->nav.setBackgroundColor(p.get("chrome")));
        nav.setPadding(dp(6),dp(6),dp(6),dp(8));
        body.addView(nav,-1,-2);
        destination(nav,"Home",R.drawable.home,true,()->scroll.smoothScrollTo(0,0));
        destination(nav,"Terminal",R.drawable.terminal,false,host::terminal);
        destination(nav,"Editor",R.drawable.editor,false,host::codeEditor);
        destination(nav,"Settings",R.drawable.settings,false,host::settings);
    }

    private int dp(int n) { return host.dp(n); }

    private TextView text(String value,int size,String role,boolean medium) {
        TextView t=new TextView(host);
        t.setText(value);
        t.setTextSize(size);
        host.style(p->t.setTextColor(p.get(role)));
        t.setSingleLine();
        t.setEllipsize(TextUtils.TruncateAt.END);
        if(medium) t.setTypeface(Typeface.create("sans-serif-medium",Typeface.NORMAL));
        return t;
    }

    private ImageButton tool(int image,String title,Runnable action) {
        ImageButton button=new ImageButton(host);
        button.setImageResource(image);
        button.setContentDescription(title);
        button.setTooltipText(title);
        host.style(p->{
            button.setColorFilter(p.get("accent"));
            host.touch(button,Color.TRANSPARENT,p.get("accent"));
        });
        button.setMinimumWidth(dp(48));
        button.setOnClickListener(v->action.run());
        return button;
    }

    private Drawable icon(int resource,int color) {
        Drawable image=host.getDrawable(resource).mutate();
        image.setTint(color);
        image.setBounds(0,0,dp(21),dp(21));
        return image;
    }

    private void destination(LinearLayout nav,String title,int image,boolean selected,Runnable open) {
        String role=selected?"accent":"muted";
        TextView item=text(title,12,role,selected);
        item.setGravity(Gravity.CENTER);
        item.setCompoundDrawablePadding(dp(5));
        item.setFocusable(true);
        item.setSelected(selected);
        host.style(p->{
            item.setCompoundDrawables(null,icon(image,p.get(role)),null,null);
            host.touch(item,Color.TRANSPARENT,p.get("accent"));
        });
        item.setOnClickListener(v->open.run());
        host.fill(nav,item);
    }

    private Button action(String label,int image,boolean primary,Runnable click) {
        Button b=primary?host.primary(label,click):host.button(label,click);
        b.setGravity(Gravity.START|Gravity.CENTER_VERTICAL);
        host.style(p->b.setCompoundDrawablesRelative(
                icon(image,p.get(primary?"solid_foreground":"accent")),null,null,null));
        b.setCompoundDrawablePadding(dp(9));
        b.setPadding(dp(14),dp(10),dp(10),dp(10));
        b.setEllipsize(TextUtils.TruncateAt.END);
        return b;
    }

    private void space(int height) { content.addView(new Space(host),1,dp(height)); }

    private void section(String title) {
        TextView label=text(title,18,"foreground",true);
        label.setPadding(0,dp(16),0,dp(10));
        content.addView(label);
    }

    private void full(Button button) {
        content.addView(button,-1,-2);
        space(8);
    }

    private void pair(Button first,Button second) {
        LinearLayout row=host.row();
        host.fill(row,first);
        row.addView(new Space(host),dp(8),1);
        host.fill(row,second);
        content.addView(row);
        space(8);
    }
    void shortcuts() {
        if(host.daemon==null) return;
        List<String> names=mods.shortcuts();
        sync.setText(mods.status()+(names.isEmpty() && mods.status().equals("Up to date")?" · Add .js files in ~/.config/jeg/mods/mobile/":""));
        for(int i=0;i<links.length;i++) {
            Button button=links[i];
            button.setVisibility(i<names.size()?View.VISIBLE:View.GONE);
            if(i<names.size()) {
                String name=names.get(i);
                button.setText(name);
                button.setOnClickListener(v->mods.open(name));
            }
        }
    }

    void refresh() {
        shortcuts();
        SharedPreferences prefs=counts(host);
        LocalDate today=LocalDate.now();
        date.setText(today.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM)));
        Set<String> stale=new HashSet<>(prefs.getAll().keySet());
        for(int i=0;i<7;i++) {
            LocalDate day=today.minusDays(6-i);
            String shell="shell"+day.toEpochDay(),mod="mod"+day.toEpochDay();
            stale.remove(shell);
            stale.remove(mod);
            shells[i]=prefs.getInt(shell,0);
            modOpens[i]=prefs.getInt(mod,0);
            days[i].setText(day.getDayOfWeek().getDisplayName(TextStyle.SHORT,Locale.getDefault()));
            numbers[i].setText(String.valueOf(day.getDayOfMonth()));
        }
        if(!stale.isEmpty()) {
            SharedPreferences.Editor edit=prefs.edit();
            for(String key:stale) edit.remove(key);
            edit.apply();
        }
        drawWeek();
    }

    private void drawWeek() {
        ThemeFiles.Palette p=host.appearance.active;
        for(int i=0;i<tabs.length;i++) {
            boolean selected=i==filter;
            tabs[i].setSelected(selected);
            tabs[i].setTextColor(p.get(selected?"foreground":"muted"));
            host.touch(tabs[i],selected?p.get("selected"):Color.TRANSPARENT,p.get("accent"));
        }
        int[] values=new int[7];
        int terminalTotal=0,modTotal=0,peak=1;
        for(int i=0;i<7;i++) {
            terminalTotal+=shells[i];
            modTotal+=modOpens[i];
            values[i]=filter==1?shells[i]:filter==2?modOpens[i]:shells[i]+modOpens[i];
            peak=Math.max(peak,values[i]);
        }
        int terminalColor=p.dark()?0xff75baff:0xff176ac4;
        int modColor=p.dark()?0xffffb765:0xffb45109;
        legend(terminalSummary,"Terminal opens  "+terminalTotal,terminalColor,filter!=2);
        legend(modSummary,"Mod opens  "+modTotal,modColor,filter!=1);
        for(int i=0;i<7;i++) {
            int value=values[i];
            String description=filter==0?shells[i]+" terminal opens, "+modOpens[i]+" mod opens":
                    value+(filter==1?" terminal opens":" mod opens");
            numbers[i].setContentDescription(days[i].getText()+" "+numbers[i].getText()+", "+description);
            int height=dp(3)+Math.round((dp(78)-dp(3))*(float)value/peak);
            int modHeight=filter==1||value==0?0:Math.round(height*(float)modOpens[i]/value);
            int gap=0;
            if(filter==0 && shells[i]>0 && modOpens[i]>0) {
                // Keep small contributions visible even beside a much busier day.
                gap=dp(1);
                height=Math.max(height,2*dp(3)+gap);
                modHeight=Math.max(dp(3),Math.min(height-gap-dp(3),modHeight));
            }
            segment(modBars[i],modHeight,modColor,gap);
            segment(terminalBars[i],height-modHeight-gap,value==0?p.get("border"):terminalColor,0);
        }
    }

    private void legend(TextView label,String title,int color,boolean visible) {
        label.setVisibility(visible?View.VISIBLE:View.GONE);
        label.setText(title);
        GradientDrawable dot=host.surface(color,5);
        dot.setSize(dp(9),dp(9));
        label.setCompoundDrawablesRelativeWithIntrinsicBounds(dot,null,null,null);
    }

    private void segment(View bar,int height,int color,int gap) {
        LinearLayout.LayoutParams layout=(LinearLayout.LayoutParams)bar.getLayoutParams();
        layout.height=height;
        layout.bottomMargin=gap;
        bar.setLayoutParams(layout);
        GradientDrawable fill=new GradientDrawable(GradientDrawable.Orientation.TOP_BOTTOM,
                new int[]{color,Color.argb(200,Color.red(color),Color.green(color),Color.blue(color))});
        bar.setBackground(fill);
    }
}

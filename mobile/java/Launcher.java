package dev.jeg.mobile;

import android.content.*;
import android.graphics.Typeface;
import android.view.*;
import android.widget.*;
import java.time.LocalDate;
import java.time.format.TextStyle;
import java.util.*;

final class Launcher {
    private final Workbench host;
    private final MobileMods mods;
    private final LinearLayout content;
    private final TextView summary, sync;
    private final Button[] links=new Button[4];
    private final TextView[] days=new TextView[7];
    private final View[] bars=new View[7];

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
        ScrollView scroll=new ScrollView(host);
        content=host.column();
        content.setPadding(host.dp(16),host.dp(12),host.dp(16),host.dp(28));
        scroll.addView(content);
        host.fill(body,scroll);
        boolean connected=host.daemon!=null;
        heading(connected?host.hostName:"This device");
        if(resume) content.addView(host.primary("Resume terminal",host::terminal));
        if(connected) {
            content.addView(host.primary("Agent chat",host::agents));
            Button local=host.button("Android shell",()->host.chooseSession(null,null));
            pair(local,host.button("Sessions",host::sessions));
            pair(host.button("New terminal",host::chooseFolder),host.button("Files",host::browse));
        } else {
            content.addView(host.primary("Android shell",host::terminal));
            pair(host.button("LAN settings",host::settings),host.button("SSH settings",host::sshSettings));
        }

        heading("Activity · Last 7 days");
        LinearLayout activity=host.column();
        host.style(p->activity.setBackgroundColor(p.get("chrome")));
        content.addView(activity);
        summary=host.label("","foreground");
        activity.addView(summary);
        LinearLayout chart=host.row();
        chart.setGravity(Gravity.BOTTOM);
        activity.addView(chart);
        for(int i=0;i<7;i++) {
            LinearLayout day=host.column();
            day.setGravity(Gravity.CENTER_HORIZONTAL);
            host.fill(chart,day);
            View bar=bars[i]=new View(host);
            boolean today=i==6;
            host.style(p->bar.setBackgroundColor(p.get(today?"accent":"muted")));
            day.addView(bar,host.dp(18),host.dp(2));
            TextView label=days[i]=host.label("",today?"accent":"muted");
            label.setGravity(Gravity.CENTER);
            label.setTextSize(12);
            label.setPadding(0,host.dp(5),0,host.dp(8));
            day.addView(label);
        }

        heading("Mobile mods");
        content.addView(host.primary("Code editor",mods::editor));
        sync=host.label("Connect to a computer to sync screens.","muted");
        content.addView(sync);
        if(connected) {
            for(int i=0;i<links.length;i++) {
                Button b=links[i]=host.button("",()->{});
                b.setVisibility(View.GONE);
                b.setGravity(Gravity.START|Gravity.CENTER_VERTICAL);
                b.setSingleLine();
                b.setEllipsize(android.text.TextUtils.TruncateAt.END);
                content.addView(b);
            }
            pair(host.button("All screens",mods::show),host.button("Sync now",()->{
                mods.start(host.daemon);
                sync.setText(mods.status());
            }));
        }
        pair(host.button("Edit view.js",host::editor),host.button("Preview",host::preview));
    }

    private void heading(String title) {
        TextView text=host.label(title,"foreground");
        text.setTypeface(Typeface.DEFAULT_BOLD);
        text.setTextSize(19);
        text.setPadding(0,host.dp(16),0,host.dp(8));
        content.addView(text);
    }

    private void pair(Button first,Button second) {
        LinearLayout row=host.row();
        host.fill(row,first);
        row.addView(new View(host),host.dp(8),1);
        host.fill(row,second);
        content.addView(row);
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
        LocalDate first=LocalDate.now().minusDays(6);
        Set<String> stale=new HashSet<>(prefs.getAll().keySet());
        int shells=0,modsOpened=0,peak=1;
        int[] total=new int[7];
        for(int i=0;i<7;i++) {
            LocalDate date=first.plusDays(i);
            String shell="shell"+date.toEpochDay(),mod="mod"+date.toEpochDay();
            stale.remove(shell);
            stale.remove(mod);
            int a=prefs.getInt(shell,0),b=prefs.getInt(mod,0);
            shells+=a;
            modsOpened+=b;
            total[i]=a+b;
            peak=Math.max(peak,total[i]);
            days[i].setText(date.getDayOfWeek().getDisplayName(TextStyle.SHORT,Locale.getDefault()));
            days[i].setContentDescription(date+", "+total[i]+" opens");
        }
        if(!stale.isEmpty()) {
            SharedPreferences.Editor edit=prefs.edit();
            for(String key:stale) edit.remove(key);
            edit.apply();
        }
        summary.setText("Terminal opens  "+shells+"     Mod opens  "+modsOpened);
        for(int i=0;i<7;i++) {
            bars[i].setAlpha(total[i]==0?.25f:1f);
            bars[i].getLayoutParams().height=host.dp(2+42*total[i]/peak);
            bars[i].requestLayout();
        }
    }
}

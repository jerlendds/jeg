package dev.jeg.mobile;

import android.app.Dialog;
import android.content.SharedPreferences;
import android.graphics.*;
import android.view.*;
import android.widget.*;

final class AvatarSettings {
    private final Workbench host;
    private final SharedPreferences prefs;
    private AgentAvatar badge;
    private int hue,mood;
    private Dialog dialog;
    private AgentAvatar preview;
    private final TextView[] moods=new TextView[4], colors=new TextView[3];
    private SeekBar spectrum;
    private static final int MINT=0xff87ffd3, DARK=0xff0c1418, CARD=0xff1a272d;

    AvatarSettings(Workbench host) {
        this.host=host;
        prefs=host.getSharedPreferences("agent-avatar",0);
    }

    void attach(LinearLayout bar) {
        badge=new AgentAvatar(host);
        badge.setOnClickListener(v->show());
        bar.addView(badge,dp(46),dp(46));
        apply();
    }

    void detach() { badge=null; }

    void touch(MotionEvent e) {
        if(badge!=null && badge.isShown() && e.getActionMasked()==MotionEvent.ACTION_DOWN)
            badge.look(e.getRawX(),e.getRawY());
    }

    private void apply() {
        if(badge!=null) badge.configure(prefs.getInt("hue",-2),prefs.getInt("mood",0));
    }

    private int dp(int n) { return host.dp(n); }

    private TextView label(String text,int size) {
        TextView v=new TextView(host);
        v.setText(text);
        v.setTextSize(size);
        v.setTextColor(Color.WHITE);
        v.setGravity(Gravity.CENTER);
        v.setPadding(dp(2),dp(5),dp(2),dp(5));
        return v;
    }

    private void select(TextView v,boolean selected) {
        v.setSelected(selected);
        v.setBackground(host.surface(selected?MINT:CARD,14));
        v.setTextColor(selected?DARK:Color.WHITE);
    }

    private TextView chip(LinearLayout row,String title,Runnable click) {
        TextView v=label(title,13);
        v.setMinHeight(dp(46));
        v.setFocusable(true);
        v.setOnClickListener(view->click.run());
        select(v,false);
        LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(0,-2,1);
        lp.setMargins(dp(2),dp(3),dp(2),dp(3));
        row.addView(v,lp);
        return v;
    }

    private LinearLayout section(LinearLayout root,String name) {
        TextView title=label(name,14);
        title.setTextColor(0xffb9cacb);
        title.setGravity(Gravity.START);
        title.setPadding(dp(4),dp(14),0,dp(4));
        root.addView(title);
        LinearLayout row=host.row();
        root.addView(row,-1,-2);
        return row;
    }

    private void refresh() {
        preview.configure(hue,mood);
        for(int i=0;i<moods.length;i++) select(moods[i],mood==i);
        for(int i=0;i<colors.length;i++) select(colors[i],Math.min(0,hue)+2==i);
        spectrum.setVisibility(hue<0?View.GONE:View.VISIBLE);
        if(hue>=0) spectrum.setProgressTintList(android.content.res.ColorStateList.valueOf(
                Color.HSVToColor(new float[]{hue,.65f,1})));
    }

    void show() {
        if(dialog!=null || host.isFinishing()) return;
        hue=prefs.getInt("hue",-2);
        mood=prefs.getInt("mood",0);
        dialog=new Dialog(host,android.R.style.Theme_Material_NoActionBar) {
            @Override public boolean dispatchTouchEvent(MotionEvent e) {
                if(e.getActionMasked()==MotionEvent.ACTION_DOWN)
                    preview.look(e.getRawX(),e.getRawY());
                return super.dispatchTouchEvent(e);
            }
        };
        LinearLayout page=host.column();
        page.setBackgroundColor(DARK);
        page.setPadding(dp(14),dp(12),dp(14),dp(10));
        TextView title=label("Customize Orbit",22);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        page.addView(title,-1,-2);
        preview=new AgentAvatar(host);
        preview.setOnClickListener(v->preview.play(1));
        page.addView(preview,new LinearLayout.LayoutParams(-1,0,1));
        ScrollView scroll=new ScrollView(host);
        page.addView(scroll,new LinearLayout.LayoutParams(-1,0,1.5f));
        LinearLayout root=host.column();
        scroll.addView(root);
        LinearLayout row=section(root,"Try an action");
        for(int i=0;i<AgentAvatar.ACTIONS.length;i++) {
            final int index=i;
            chip(row,AgentAvatar.ACTIONS[i],()->preview.play(index));
        }
        LinearLayout footer=host.row();
        page.addView(footer,-1,-2);
        chip(footer,"Cancel",()->dialog.cancel());
        select(chip(footer,"Save",()->{
            prefs.edit().putInt("hue",hue)
                    .putInt("mood",mood).apply();
            apply();
            dialog.dismiss();
        }),true);
        refresh();
        dialog.setContentView(page);
        dialog.setOnDismissListener(d->{
            dialog=null;
            preview=null;
            spectrum=null;
            java.util.Arrays.fill(colors,null);
            java.util.Arrays.fill(moods,null);
        });
        dialog.show();
    }

    void close() { if(dialog!=null) dialog.dismiss(); }
}

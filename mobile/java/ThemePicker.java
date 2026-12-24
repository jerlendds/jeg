package dev.jeg.mobile;

import android.app.Activity;
import android.app.Dialog;
import android.content.res.ColorStateList;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.*;
import android.text.SpannableString;
import android.text.Spanned;
import android.text.style.ForegroundColorSpan;
import android.view.*;
import android.widget.*;
import dev.jeg.mobile.ThemeFiles.Palette;

/** A live picker. The terminal or unsaved editor stays mounted under it. */
final class ThemePicker extends Dialog {
    private final Activity host;
    private final Appearance themes;
    private final ScrollView scroll;

    ThemePicker(Activity host,Appearance themes) {
        super(host,android.R.style.Theme_Material_Dialog_NoActionBar);
        this.host=host;
        this.themes=themes;
        getWindow().setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
        getWindow().setDimAmount(.46f);
        scroll=new ScrollView(host);
        scroll.setClipToOutline(true);
        setContentView(scroll);
        refresh();
    }

    private int dp(int n) { return Math.round(n*host.getResources().getDisplayMetrics().density); }
    private GradientDrawable surface(int color,int radius) {
        GradientDrawable d=new GradientDrawable();
        d.setColor(color); d.setCornerRadius(dp(radius)); return d;
    }
    private Drawable ripple(GradientDrawable background) {
        return new RippleDrawable(ColorStateList.valueOf(0x33000000 | (themes.active.get("accent") & 0xffffff)),background,null);
    }
    private LinearLayout layout(int orientation) {
        LinearLayout box=new LinearLayout(host);
        box.setOrientation(orientation); box.setGravity(Gravity.CENTER_VERTICAL);
        return box;
    }
    private TextView label(String value,int color,int size) {
        TextView v=new TextView(host);
        v.setText(value); v.setTextColor(color); v.setTextSize(size);
        return v;
    }
    private Button button(String text,int fg,int bg,Runnable run) {
        Button b=new Button(host);
        b.setStateListAnimator(null);
        b.setAllCaps(false); b.setText(text); b.setTextColor(fg); b.setTextSize(14);
        b.setMinWidth(0); b.setMinimumWidth(dp(48)); b.setMinHeight(dp(48));
        b.setPadding(dp(8),0,dp(8),0); b.setBackground(ripple(surface(bg,10)));
        b.setOnClickListener(v->run.run()); return b;
    }
    private void gap(LinearLayout parent,int height) {
        parent.addView(new Space(host),-1,dp(height));
    }
    private void preview(LinearLayout body,Palette p) {
        LinearLayout sample=layout(LinearLayout.VERTICAL);
        sample.setBackground(surface(p.terminalBackground,14));
        sample.setPadding(dp(15),dp(12),dp(15),dp(12));
        TextView line=label("",p.terminalForeground,14);
        line.setTypeface(Typeface.MONOSPACE);
        SpannableString text=new SpannableString("❯  jeg  ./workspace");
        text.setSpan(new ForegroundColorSpan(p.get("ansi2")),0,1,Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        text.setSpan(new ForegroundColorSpan(p.get("ansi4")),3,6,Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        line.setText(text); sample.addView(line);
        gap(sample,8);
        TextView title=label(p.name,p.get("accent"),15);
        title.setTypeface(Typeface.MONOSPACE,Typeface.BOLD);
        sample.addView(title);
        body.addView(sample);
    }

    private View choice(Palette p) {
        Palette now=themes.active;
        boolean selected=p.name.equals(p.dark()?themes.dark:themes.light);
        LinearLayout row=layout(LinearLayout.HORIZONTAL);
        row.setPadding(dp(13),dp(11),dp(12),dp(11));
        row.setMinimumHeight(dp(64));
        GradientDrawable card=surface(p.get("background"),12);
        card.setStroke(dp(selected?2:1),selected ? now.get("accent") : now.get("border"));
        row.setBackground(ripple(card));
        LinearLayout text=layout(LinearLayout.VERTICAL);
        TextView title=label(p.name,p.get("foreground"),15);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        text.addView(title);
        text.addView(label(p.dark()?"Dark":"Light",p.get("muted"),12));
        row.addView(text,new LinearLayout.LayoutParams(0,-2,1));
        for(String key:new String[]{"ansi1","ansi3","ansi2","ansi4","ansi5"}) {
            View swatch=new View(host); swatch.setBackground(surface(p.get(key),8));
            LinearLayout.LayoutParams params=new LinearLayout.LayoutParams(dp(12),dp(12));
            params.setMarginStart(dp(3)); row.addView(swatch,params);
        }
        TextView check=label(selected?"✓":"",p.get("accent"),18);
        check.setGravity(Gravity.END); row.addView(check,dp(27),-2);
        row.setSelected(selected);
        row.setContentDescription(p.name+", "+p.appearance+(selected?", selected":""));
        row.setFocusable(true);
        row.setOnClickListener(v->themes.choose(themes.mode,p));
        return row;
    }

    void refresh() {
        int offset=scroll.getScrollY();
        Palette p=themes.active;
        int accent=p.get("accent"), bg=p.get("surface");
        scroll.removeAllViews();
        scroll.setBackground(surface(bg,22));
        LinearLayout body=layout(LinearLayout.VERTICAL);
        body.setPadding(dp(18),dp(12),dp(18),dp(18));
        LinearLayout title=layout(LinearLayout.HORIZONTAL);
        TextView heading=label("Appearance",p.get("foreground"),21);
        heading.setTypeface(Typeface.DEFAULT_BOLD);
        title.addView(heading,new LinearLayout.LayoutParams(0,-2,1));
        title.addView(button("Done",accent,bg,this::dismiss));
        body.addView(title);
        gap(body,8);
        LinearLayout modes=layout(LinearLayout.HORIZONTAL);
        modes.setBackground(surface(p.get("background"),12));
        modes.setPadding(dp(3),dp(3),dp(3),dp(3));
        for(String mode:new String[]{"system","light","dark"}) {
            boolean active=mode.equals(themes.mode);
            String name=Character.toUpperCase(mode.charAt(0))+mode.substring(1);
            Button b=button(name,active?p.get("solid_foreground"):p.get("muted"),
                    active?p.get("solid"):Color.TRANSPARENT,()->themes.choose(mode,null));
            b.setSelected(active);
            modes.addView(b,new LinearLayout.LayoutParams(0,dp(48),1));
        }
        body.addView(modes);
        gap(body,12);
        preview(body,p);
        gap(body,16);
        boolean system=themes.mode.equals("system");
        body.addView(label(system?"Choose a theme for each system appearance.":
                (p.dark()?"Dark themes":"Light themes"),p.get("muted"),13));
        for(Palette option:themes.choices) {
            if(!system && !option.appearance.equals(themes.mode)) continue;
            gap(body,8);
            body.addView(choice(option));
        }
        gap(body,12);
        if(themes.supportsRemote()) {
            body.addView(button("Import from desktop Zed",accent,p.get("raised"),themes::importRemote));
            gap(body,8);
        }
        body.addView(button("Import JSON theme",accent,p.get("raised"),themes::browse));
        scroll.addView(body);
        scroll.post(()->scroll.scrollTo(0,offset));
    }

    @Override public void show() {
        super.show();
        int available=host.getWindow().getDecorView().getWidth();
        getWindow().setLayout(available>0?Math.min(dp(456),available-dp(24)):-1,-2);
    }
}

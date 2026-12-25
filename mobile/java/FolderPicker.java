package dev.jeg.mobile;

import android.app.Dialog;
import android.graphics.Typeface;
import android.graphics.drawable.*;
import android.text.*;
import android.view.*;
import android.view.inputmethod.*;
import android.widget.*;
import java.io.File;
import java.util.*;
import java.util.function.Consumer;
import dev.jeg.mobile.ThemeFiles.Palette;

/** One directory picker for opening a shell and navigating Files. */
final class FolderPicker extends Dialog {
    private final Workbench host;
    private final Remote remote;
    private final String current;
    private final Consumer<String> choose;
    private final Palette colors;
    private final int page;
    private final EditText path;
    private final ListView list;
    private final ArrayList<Item> items=new ArrayList<>();
    private final TextView action,up,places;
    private int request;
    private String directory;

    private record Item(String name,String path) {}

    FolderPicker(Workbench host,Remote remote,String current,boolean shell,Consumer<String> choose) {
        super(host,android.R.style.Theme_Material_Dialog_NoActionBar);
        this.host=host;
        this.remote=remote;
        this.current=current;
        this.choose=choose;
        page=host.page;
        colors=host.appearance.active;
        Window window=getWindow();
        window.setBackgroundDrawable(new ColorDrawable(0));
        window.setDimAmount(.55f);
        window.setGravity(Gravity.BOTTOM|Gravity.CENTER_HORIZONTAL);
        window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE |
                WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN);
        LinearLayout body=host.column();
        body.setBackground(shape("popover",24));
        body.setPadding(dp(16),dp(12),dp(16),dp(14));
        body.setFocusableInTouchMode(true);
        LinearLayout top=host.row();
        top.setGravity(Gravity.CENTER_VERTICAL);
        LinearLayout titles=host.column();
        titles.addView(text(shell?"New terminal":"Open folder","foreground",21,true));
        titles.addView(text(host.hostName,"muted",12,false));
        host.fill(top,titles);
        top.addView(icon(R.drawable.clear,"Close",this::dismiss));
        body.addView(top);
        body.addView(new Space(host),-1,dp(10));

        LinearLayout input=host.row();
        input.setGravity(Gravity.CENTER_VERTICAL);
        GradientDrawable outline=shape("surface",14);
        outline.setStroke(dp(1),colors.get("input"));
        input.setBackground(outline);
        path=new EditText(host);
        path.setSingleLine();
        path.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        path.setImeOptions(EditorInfo.IME_ACTION_GO);
        path.setHint("/absolute/path");
        path.setContentDescription("Directory on "+host.hostName);
        path.setHintTextColor(colors.get("muted"));
        path.setTextColor(colors.get("foreground"));
        path.setTextSize(14);
        path.setTypeface(Typeface.MONOSPACE);
        path.setBackground(null);
        path.setPadding(dp(12),0,0,0);
        Appearance.styleInput(path,colors);
        path.setOnEditorActionListener((v,a,e)->{browseTyped();return true;});
        host.fill(input,path);
        input.addView(button("Browse",false,this::browseTyped));
        body.addView(input);
        LinearLayout nav=host.row();
        nav.setGravity(Gravity.CENTER_VERTICAL);
        places=button("‹  Locations",false,this::locations);
        up=button("↑  Parent",false,()->browse(new File(directory).getParent()));
        nav.addView(places);
        nav.addView(up);
        body.addView(nav);
        list=new ListView(host);
        list.setDivider(null);
        list.setDividerHeight(dp(5));
        list.setAdapter(new BaseAdapter() {
            public int getCount() { return items.size(); }
            public Item getItem(int index) { return items.get(index); }
            public long getItemId(int index) { return index; }
            public boolean areAllItemsEnabled() { return false; }
            public boolean isEnabled(int index) { return getItem(index).path()!=null; }
            public View getView(int index,View recycled,ViewGroup parent) { return row(getItem(index)); }
        });
        host.fill(body,list);
        body.addView(new Space(host),-1,dp(8));
        action=button(shell?"Open terminal":"Open folder",true,()->{
            String value=typed();
            if(value!=null) select(value);
        });
        body.addView(action,-1,-2);
        setContentView(body);
        setCanceledOnTouchOutside(true);
    }

    @Override protected void onStart() {
        super.onStart();
        View parent=host.getWindow().getDecorView();
        getWindow().setLayout(Math.min(dp(550),parent.getWidth()-dp(16)),
                Math.min(dp(690),Math.round(parent.getHeight()*.86f)));
        locations();
    }

    private int dp(int n) { return host.dp(n); }
    private GradientDrawable shape(String role,int radius) {
        GradientDrawable bg=new GradientDrawable();
        bg.setColor(colors.get(role));
        bg.setCornerRadius(dp(radius));
        return bg;
    }
    private TextView text(String value,String role,int size,boolean bold) {
        TextView v=new TextView(host);
        v.setText(value);
        v.setTextSize(size);
        v.setTextColor(colors.get(role));
        if(bold) v.setTypeface(Typeface.DEFAULT_BOLD);
        v.setSingleLine();
        v.setEllipsize(TextUtils.TruncateAt.MIDDLE);
        return v;
    }
    private TextView button(String label,boolean primary,Runnable run) {
        TextView v=text(label,primary?"solid_foreground":"accent",15,true);
        v.setGravity(Gravity.CENTER);
        v.setPadding(dp(12),0,dp(12),0);
        host.touch(v,primary?colors.get("solid"):0,colors.get("accent"));
        v.setOnClickListener(view->run.run());
        v.setFocusable(true);
        return v;
    }
    private ImageButton icon(int resource,String label,Runnable run) {
        ImageButton v=new ImageButton(host);
        v.setImageResource(resource);
        v.setContentDescription(label);
        v.setMinimumWidth(dp(48));
        v.setColorFilter(colors.get("accent"));
        host.touch(v,0,colors.get("accent"));
        v.setOnClickListener(view->run.run());
        return v;
    }

    private View row(Item item) {
        if(item.path()==null) {
            TextView heading=text(item.name(),"muted",13,true);
            heading.setSingleLine(false);
            heading.setEllipsize(null);
            heading.setPadding(dp(4),dp(14),0,dp(5));
            return heading;
        }
        LinearLayout row=host.row();
        row.setGravity(Gravity.CENTER_VERTICAL);
        row.setPadding(dp(10),dp(6),0,dp(6));
        boolean active=item.path().equals(current);
        host.touch(row,colors.get(active?"selected":"surface"),colors.get("accent"));
        ImageView folder=new ImageView(host);
        folder.setImageResource(R.drawable.folder);
        folder.setColorFilter(colors.get("accent"));
        folder.setBackground(shape(active?"surface":"selected",12));
        folder.setPadding(dp(9),dp(9),dp(9),dp(9));
        row.addView(folder,dp(40),dp(40));
        LinearLayout labels=host.column();
        labels.setPadding(dp(12),0,0,0);
        labels.addView(text(item.name(),"foreground",16,true),-1,-2);
        if(directory==null) labels.addView(text(item.path(),"muted",12,false),-1,-2);
        host.fill(row,labels);
        ImageButton arrow=icon(R.drawable.chevron,"Browse "+item.path(),()->browse(item.path()));
        arrow.setRotation(90);
        row.addView(arrow);
        row.setOnClickListener(v->{if(directory==null) select(item.path()); else browse(item.path());});
        return row;
    }

    private String typed() {
        String value=path.getText().toString();
        if(!value.startsWith("/") || value.indexOf(0)>=0) {
            path.setError("Enter an absolute directory path");
            path.requestFocus();
            return null;
        }
        return value;
    }
    private void browseTyped() {
        String value=typed();
        if(value!=null) browse(value);
    }
    private void select(String value) {
        if(host.page!=page || host.daemon!=remote) return;
        dismiss();
        choose.accept(value);
    }

    private void update(List<Item> rows) {
        items.clear();
        items.addAll(rows);
        ((BaseAdapter)list.getAdapter()).notifyDataSetChanged();
        list.setSelection(0);
    }
    private void section(List<Item> rows,String title,Collection<String> paths,Set<String> seen) {
        boolean first=true;
        for(String value:paths) {
            if(!value.startsWith("/") || !seen.add(value)) continue;
            if(first) rows.add(new Item(title,null));
            first=false;
            String name=new File(value).getName();
            rows.add(new Item(name.isEmpty()?"Filesystem root":name,value));
        }
    }
    private void locations() { load(null); }
    private void browse(String value) {
        if(value!=null) load(new File(value).toPath().normalize().toString());
    }
    private void load(String value) {
        int token=++request;
        directory=value;
        places.setVisibility(value==null?View.GONE:View.VISIBLE);
        up.setVisibility(value==null || value.equals("/")?View.GONE:View.VISIBLE);
        path.setText(value==null?current:value);
        path.setSelection(path.length());
        path.clearFocus();
        host.getSystemService(InputMethodManager.class).hideSoftInputFromWindow(path.getWindowToken(),0);
        update(Collections.singletonList(new Item("Loading folders…",null)));
        host.worker.execute(()->{
            List<Item> rows=new ArrayList<>();
            try {
                if(value==null) {
                    Remote.Places data=remote.places();
                    Set<String> seen=new HashSet<>();
                    section(rows,"Recent workspaces",data.recent(),seen);
                    if(current!=null) section(rows,"Current folder",Collections.singletonList(current),seen);
                    section(rows,"Locations",data.shortcuts(),seen);
                } else {
                    for(String entry:remote.list(value)) {
                        if(!entry.endsWith("/")) continue;
                        File child=new File(value,entry);
                        rows.add(new Item(child.getName(),child.getPath()));
                    }
                    if(rows.isEmpty()) rows.add(new Item("No subfolders",null));
                }
            } catch(Exception error) {
                rows.add(new Item(Problems.describe(error),null));
            }
            host.ui.post(()->{
                if(isShowing() && token==request && page==host.page && host.daemon==remote) update(rows);
            });
        });
    }
}

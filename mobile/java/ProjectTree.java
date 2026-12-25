package dev.jeg.mobile;

import android.graphics.Typeface;
import android.text.*;
import android.view.*;
import android.widget.*;
import java.io.File;
import java.util.*;
import java.util.function.Consumer;
import dev.jeg.mobile.ThemeFiles.Palette;

/** Lazily expand remote directories without leaving the active editor. */
final class ProjectTree {
    private final Workbench host;
    private final Remote remote;
    private final Consumer<String> openFile;
    private final SlidingDrawer drawer;
    private final Map<String,List<String>> children=new HashMap<>();
    private final Set<String> expanded=new HashSet<>(), pending=new HashSet<>();
    private final List<String> roots=new ArrayList<>();
    private final ArrayList<Row> visible=new ArrayList<>();
    private final Rows rows=new Rows();
    private final LinearLayout rail;
    private final EditText filter;
    private final TextView status;
    private final ListView list;
    private static final String MODS="Mobile Mods";
    private String root, selected;
    private int generation;
    private record Row(String path,int depth,boolean folder) {}

    ProjectTree(Workbench host,LinearLayout body,Remote remote,String folder,Consumer<String> openFile) {
        this.host=host;
        this.remote=remote;
        this.openFile=openFile;
        root=folder;
        if(root!=null) {
            roots.add(root);
            expanded.add(root);
        }
        expanded.add(MODS);
        drawer=new SlidingDrawer(host,body,()->load(root));
        LinearLayout panel=drawer.panel;
        panel.setOrientation(LinearLayout.HORIZONTAL);
        ScrollView projects=new ScrollView(host);
        rail=host.column();
        projects.addView(rail);
        panel.addView(projects,host.dp(60),-1);
        panel.addView(host.divider(),host.dp(1),-1);
        LinearLayout tree=host.column();
        panel.addView(tree,new LinearLayout.LayoutParams(0,-1,1));
        LinearLayout tools=host.row();
        tools.setGravity(Gravity.END|Gravity.CENTER_VERTICAL);
        tools.addView(host.icon(R.drawable.retry,"Refresh tree",this::refresh));
        filter=host.field("Filter expanded files","");
        filter.setSingleLine();
        filter.setVisibility(View.GONE);
        filter.addTextChangedListener(new TextWatcher() {
            public void beforeTextChanged(CharSequence s,int start,int count,int after) {}
            public void onTextChanged(CharSequence s,int start,int before,int count) { rebuild(); }
            public void afterTextChanged(Editable text) {}
        });
        tools.addView(host.icon(R.drawable.search,"Filter tree",()->{
            if(filter.isShown()) clearFilter();
            else { filter.setVisibility(View.VISIBLE); host.showKeyboard(filter); }
        }));
        tools.addView(host.icon(R.drawable.close_small,"Close project tree",this::close));
        tree.addView(tools,-1,host.dp(52));
        tree.addView(host.divider(),-1,host.dp(1));
        tree.addView(filter);
        status=host.label("","muted");
        status.setVisibility(View.GONE);
        tree.addView(status);
        list=new ListView(host);
        list.setDivider(null);
        list.setAdapter(rows);
        host.fill(tree,list);
        host.style(p->{
            panel.setBackgroundColor(p.get("chrome"));
            renderRail(p);
            rows.notifyDataSetChanged();
        });
        rebuild();
        host.setContentView(drawer);
    }

    private void click(Row item) {
        if(item.folder) {
            if(!expanded.remove(item.path)) {
                expanded.add(item.path);
                if(!item.path.startsWith(MODS)) load(item.path);
            }
            rebuild();
        } else {
            close();
            openFile.accept(item.path);
        }
    }

    void show() { drawer.show(); }
    boolean close() {
        if(!drawer.close()) return false;
        clearFilter();
        return true;
    }
    void select(String path) { selected=path; rows.notifyDataSetChanged(); }

    private void clearFilter() {
        filter.setText("");
        filter.setVisibility(View.GONE);
    }

    private void choose(String folder) {
        root=folder;
        if(!roots.contains(folder)) roots.add(folder);
        expanded.add(root);
        clearFilter();
        renderRail(host.appearance.active);
        load(root);
        rebuild();
        list.setSelection(0);
    }

    private void renderRail(Palette p) {
        rail.removeAllViews();
        railItem("Mods",MODS,R.drawable.mobile_code,root==null,()->{
            expanded.add(MODS);
            clearFilter();
            rebuild();
            list.setSelection(0);
        },p);
        for(String path:roots) {
            String name=new File(path).getName();
            railItem(name.isEmpty()?"/":name,path,R.drawable.folder,path.equals(root),()->choose(path),p);
        }
        if(remote!=null) railItem("Add","Add project",R.drawable.add_file,false,
            ()->new FolderPicker(host,remote,root,false,this::choose).show(),p);
    }

    private void railItem(String name,String description,int icon,boolean active,Runnable action,Palette p) {
        TextView item=new TextView(host);
        item.setText(name);
        item.setContentDescription(description);
        item.setTooltipText(description);
        item.setSingleLine();
        item.setEllipsize(TextUtils.TruncateAt.END);
        item.setTextSize(11);
        item.setGravity(Gravity.CENTER);
        item.setCompoundDrawablesWithIntrinsicBounds(0,icon,0,0);
        item.setCompoundDrawablePadding(host.dp(4));
        int tint=p.get(active?"accent":"foreground");
        item.setCompoundDrawableTintList(android.content.res.ColorStateList.valueOf(tint));
        item.setTextColor(tint);
        host.touch(item,p.get(active?"selected":"chrome"),p.get("accent"));
        item.setPadding(host.dp(4),host.dp(7),host.dp(4),host.dp(7));
        item.setOnClickListener(v->action.run());
        LinearLayout.LayoutParams size=new LinearLayout.LayoutParams(-1,-2);
        size.setMargins(host.dp(3),host.dp(6),host.dp(3),0);
        rail.addView(item,size);
    }

    private void refresh() {
        generation++;
        children.clear();
        pending.clear();
        expanded.clear();
        expanded.add(MODS);
        if(remote!=null) host.mods.start(remote);
        if(root!=null) expanded.add(root);
        rebuild();
        load(root);
    }

    private void load(String path) {
        if(path==null || children.containsKey(path) || !pending.add(path)) return;
        int token=host.page, request=generation;
        status.setText("Loading…");
        status.setVisibility(View.VISIBLE);
        host.worker.execute(()->{
            try {
                List<String> names=new ArrayList<>(remote.list(path));
                names.sort(Comparator.comparing((String n)->!n.endsWith("/")).thenComparing(String.CASE_INSENSITIVE_ORDER));
                host.ui.post(()->{
                    if(host.page!=token || generation!=request) return;
                    pending.remove(path);
                    children.put(path,names);
                    if(pending.isEmpty()) status.setVisibility(View.GONE);
                    rebuild();
                });
            } catch(Exception error) {
                host.ui.post(()->{
                    if(host.page!=token || generation!=request) return;
                    pending.remove(path);
                    expanded.remove(path);
                    status.setText(Problems.describe(error));
                    status.setVisibility(View.VISIBLE);
                    rebuild();
                });
            }
        });
    }

    void rebuild() {
        visible.clear();
        String query=filter.getText().toString().trim().toLowerCase(Locale.ROOT);
        visible.add(new Row(MODS,0,true));
        ModProject project=host.mods.project(remote);
        if(project!=null && expanded.contains(MODS)) {
            for(String path:project.names.keySet()) {
                String relative=path.substring(project.root.length()+1);
                if(!relative.toLowerCase(Locale.ROOT).contains(query)) continue;
                if(relative.contains("/")) {
                    String folder=MODS+"/"+project.names.get(path);
                    visible.add(new Row(folder,1,true));
                    if(expanded.contains(folder)) visible.add(new Row(path,2,false));
                } else visible.add(new Row(path,1,false));
            }
        }
        if(root!=null) append(root,0,true,query);
        rows.notifyDataSetChanged();
    }

    private void append(String path,int depth,boolean folder,String query) {
        int index=visible.size();
        visible.add(new Row(path,depth,folder));
        if(folder && expanded.contains(path)) {
            for(String name:children.getOrDefault(path,Collections.emptyList()))
                append(new File(path,name).getPath(),depth+1,name.endsWith("/"),query);
        }
        if(depth>0 && index+1==visible.size() &&
                !new File(path).getName().toLowerCase(Locale.ROOT).contains(query)) visible.remove(index);
    }

    static int icon(String name) {
        String lower=name.toLowerCase(Locale.ROOT);
        if(lower.endsWith(".py")) return R.drawable.python_file;
        if(lower.endsWith(".md")) return R.drawable.markdown;
        if(lower.matches(".*[.](js|ts|jsx|tsx|rs|java|kt|cpp|c|go|svg|html|css|json|xml|sh|rb)"))
            return R.drawable.editor;
        return R.drawable.document;
    }

    private final class Rows extends BaseAdapter {
        public int getCount() { return visible.size(); }
        public Row getItem(int i) { return visible.get(i); }
        public long getItemId(int i) { return i; }
        public View getView(int i,View recycled,ViewGroup parent) {
            LinearLayout line=(LinearLayout)recycled;
            if(line==null) {
                line=host.row();
                line.setGravity(Gravity.CENTER_VERTICAL);
                line.setMinimumHeight(host.dp(37));
                line.addView(new ImageView(host),host.dp(14),host.dp(14));
                line.addView(new ImageView(host),host.dp(18),host.dp(18));
                TextView label=new TextView(host);
                label.setTextSize(14);
                label.setSingleLine();
                label.setEllipsize(TextUtils.TruncateAt.MIDDLE);
                label.setPadding(host.dp(8),0,host.dp(6),0);
                host.fill(line,label);
            }
            Row row=getItem(i);
            Palette p=host.appearance.active;
            boolean current=row.path.equals(selected);
            line.setPadding(host.dp(5+Math.min(8,row.depth)*14),0,0,0);
            line.setBackgroundColor(p.get(current?"selected":"chrome"));
            ImageView arrow=(ImageView)line.getChildAt(0), type=(ImageView)line.getChildAt(1);
            arrow.setImageResource(row.folder?R.drawable.chevron:0);
            arrow.setRotation(expanded.contains(row.path)?180:90);
            arrow.setColorFilter(p.get("muted"));
            String name=new File(row.path).getName();
            if(row.path.equals(MODS) && remote==null) name+=" (offline)";
            int icon=row.folder?R.drawable.tree_folder:icon(name);
            type.setImageResource(icon);
            type.setColorFilter(p.get(name.startsWith(".")?"muted":row.folder||current?"accent":"foreground"));
            TextView label=(TextView)line.getChildAt(2);
            label.setText(name.isEmpty()?"/":name);
            label.setTextColor(p.get(current?"accent":icon==R.drawable.editor ||
                    icon==R.drawable.python_file?"syntax.string":"foreground"));
            label.setTypeface(row.depth==0?Typeface.DEFAULT_BOLD:Typeface.SANS_SERIF);
            line.setOnClickListener(v->click(row));
            line.setOnLongClickListener(v->{host.toast(row.path);return true;});
            return line;
        }
    }
}

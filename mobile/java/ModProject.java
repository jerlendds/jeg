package dev.jeg.mobile;

import java.util.*;
import org.json.JSONObject;

/** Only expose entry points selected by the paired host's screen discovery. */
final class ModProject {
    final String root;
    final Map<String,String> names=new TreeMap<>();
    final Map<String,String> sources=new HashMap<>();

    ModProject(JSONObject snapshot) {
        root=snapshot.optString("root","");
        JSONObject paths=snapshot.optJSONObject("paths"), screens=snapshot.optJSONObject("screens");
        if(!root.startsWith("/") || paths==null || screens==null) return;
        paths.keys().forEachRemaining(name->{
            if(!name.matches("[A-Za-z0-9_-]{1,64}") || !screens.has(name)) return;
            String relative=paths.optString(name);
            if(!relative.equals(name+".js") && !relative.equals(name+"/View.js")
                    && !relative.equals(name+"/main.js")) return;
            String path=root+"/"+relative;
            names.put(path,name);
            sources.put(path,screens.optString(name));
        });
    }
}

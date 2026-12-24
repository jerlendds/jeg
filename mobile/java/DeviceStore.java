package dev.jeg.mobile;

import android.content.SharedPreferences;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.security.KeyStore;
import java.util.*;
import javax.crypto.*;
import javax.crypto.spec.GCMParameterSpec;
import org.json.JSONObject;

/** Encrypt device credentials with a non-exportable, app-specific Android Keystore key. */
final class DeviceStore {
    private static final String ALIAS="dev.jeg.mobile.link.v1";
    private static final String PREFIX="paired:";
    private final SharedPreferences data;
    DeviceStore(SharedPreferences data) { this.data=data; }

    private static synchronized SecretKey key(boolean create) throws Exception {
        KeyStore store=KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        if (store.containsAlias(ALIAS)) return (SecretKey)store.getKey(ALIAS,null);
        if (!create) throw new IOException("Device key unavailable. Forget this computer and pair it again.");
        KeyGenerator generator=KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES,"AndroidKeyStore");
        generator.init(new KeyGenParameterSpec.Builder(ALIAS,
                KeyProperties.PURPOSE_ENCRYPT|KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256).build());
        return generator.generateKey();
    }

    void save(Direct.Grant grant) throws Exception {
        String address=grant.target.address();
        Cipher cipher=Cipher.getInstance("AES/GCM/NoPadding");
        cipher.init(Cipher.ENCRYPT_MODE,key(true));
        cipher.updateAAD(address.getBytes(StandardCharsets.UTF_8));
        byte[] bytes=grant.forEncryption().toString().getBytes(StandardCharsets.UTF_8);
        try {
            Base64.Encoder encoder=Base64.getEncoder();
            String value=encoder.encodeToString(cipher.getIV())+"."+encoder.encodeToString(cipher.doFinal(bytes));
            if (!data.edit().putString(PREFIX+address,value).commit())
                throw new IOException("Could not save this device. Check free storage.");
        } finally { Arrays.fill(bytes,(byte)0); }
    }

    Direct.Grant load(String address) throws Exception {
        String[] value=data.getString(PREFIX+address,"").split("\\.",-1);
        if(value.length!=2) throw new IOException("No saved credential. Pair this phone again.");
        Base64.Decoder decoder=Base64.getDecoder();
        Cipher cipher=Cipher.getInstance("AES/GCM/NoPadding");
        cipher.init(Cipher.DECRYPT_MODE,key(false),new GCMParameterSpec(128,decoder.decode(value[0])));
        cipher.updateAAD(address.getBytes(StandardCharsets.UTF_8));
        byte[] bytes=cipher.doFinal(decoder.decode(value[1]));
        try {
            return new Direct.Grant(new JSONObject(new String(bytes,StandardCharsets.UTF_8)));
        } finally { Arrays.fill(bytes,(byte)0); }
    }

    List<String> addresses() {
        List<String> list=new ArrayList<>();
        for(String k:data.getAll().keySet()) if(k.startsWith(PREFIX)) list.add(k.substring(PREFIX.length()));
        Collections.sort(list);
        return list;
    }
    void forget(String address) {
        if(address.equals(lastHost())) disconnect();
        data.edit().remove(PREFIX+address).apply();
    }
    void remember(String address,String id) {
        data.edit().putString("lastHost",address).putString("lastSession",id).apply();
    }
    void disconnect() { data.edit().remove("lastHost").remove("lastSession").apply(); }
    String lastHost() {return data.getString("lastHost",null);}
    String lastSession() {return data.getString("lastSession",null);}
}

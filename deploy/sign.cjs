// stdin carries the DPAPI-unwrapped PKCS8 key only for signing, never argv.
const fs=require("node:fs"), crypto=require("node:crypto");
if(process.argv[2]==="init"){
 const kp=crypto.generateKeyPairSync("ed25519");
 fs.writeFileSync("update.pub",kp.publicKey.export({format:"der",type:"spki"}).subarray(-32),{flag:"wx"});
 process.stdout.write(kp.privateKey.export({type:"pkcs8",format:"der"}).toString("base64"));
}else{
 const key=crypto.createPrivateKey({key:Buffer.from(fs.readFileSync(0,"utf8").trim(),"base64"),type:"pkcs8",format:"der"});
 const pub=crypto.createPublicKey(key).export({format:"der",type:"spki"}).subarray(-32);
 if(!pub.equals(fs.readFileSync("update.pub")))throw Error("Wrong signing key");
 const file=fs.readFileSync("target/release/ousecraft.exe");
 const version=JSON.parse(fs.readFileSync("tauri.conf.json","utf8").replace(/^\uFEFF/,"")).version;
 const sha256=crypto.createHash("sha256").update(file).digest("hex");
 const size=file.length;
 const signed=Buffer.from(["OuseCraft-win64",version,size,sha256].join("\n"));
 const signature=crypto.sign(null,signed,key).toString('hex');
 fs.writeFileSync("work/latest.json",JSON.stringify({version,size,sha256,signature})+"\n");
 console.log("Signed OuseCraft "+version+"  "+sha256);
}

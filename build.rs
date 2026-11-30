// Deterministic, supersampled app icon; Windows resources are build-time only.
// Geometry mirrors assets/icon.svg. No image library or network needed to draw it.
use std::{fs, path::PathBuf};
type Rgba = [u8;4];
fn dist_segment(x:f64,y:f64,a:(f64,f64),b:(f64,f64))->f64 {
    let (dx,dy)=(b.0-a.0,b.1-a.1);
    let t=(((x-a.0)*dx+(y-a.1)*dy)/(dx*dx+dy*dy)).clamp(0.0,1.0);
    ((x-a.0-t*dx).powi(2)+(y-a.1-t*dy).powi(2)).sqrt()
}
fn pixel(x:f64,y:f64)->Rgba{
    let navy=[20,41,60,255];
    let (dx,dy)=((x-32.0).abs()-17.0,(y-32.0).abs()-17.0);
    if dx.max(0.0).hypot(dy.max(0.0))>13.0 {return [0,0,0,0];}
    let mut color=navy;
    let body=x>=14.0&&x<=50.0&&y>=19.0&&(y<=43.0||((x-32.0)/18.0).powi(2)+((y-43.0)/6.0).powi(2)<=1.0);
    if body {
        color=[57,121,180,255];
        if x<15.3||x>48.7||(y>43.0&&((x-32.0)/16.7).powi(2)+((y-43.0)/4.7).powi(2)>1.0){color=[155,213,255,255];}
    }
    let top=((x-32.0)/18.0).powi(2)+((y-19.0)/7.0).powi(2);
    if top<=1.0 {
        color=if ((x-32.0)/16.8).powi(2)+((y-19.0)/5.8).powi(2)>1.0 {[193,231,255,255]} else {[107,184,235,255]};
    }
    let points=[(9.,35.),(20.,35.),(26.,28.),(32.,44.),(40.,30.),(45.,35.),(55.,35.)];
    let d=points.windows(2).map(|p|dist_segment(x,y,p[0],p[1])).fold(f64::INFINITY,f64::min);
    if d<=3.5 {color=navy;}
    if d<=1.8 {color=[113,239,173,255];}
    color
}
fn render(size:usize)->Vec<u8>{
    let mut out=Vec::with_capacity(size*size*4);
    for y in 0..size {
        for x in 0..size {
            let mut sums=[0u32;4];
            for sy in 0..4 {for sx in 0..4 {
                let p=pixel((x as f64+(sx as f64+0.5)/4.0)*64.0/size as f64,
                            (y as f64+(sy as f64+0.5)/4.0)*64.0/size as f64);
                let a=u32::from(p[3]);
                for i in 0..3 {sums[i]+=u32::from(p[i])*a;}
                sums[3]+=a;
            }}
            if sums[3]==0 {out.extend_from_slice(&[0,0,0,0]);}
            else {out.extend_from_slice(&[(sums[0]/sums[3]) as u8,(sums[1]/sums[3]) as u8,(sums[2]/sums[3]) as u8,(sums[3]/16) as u8]);}
        }
    }
    out
}
fn u16le(out:&mut Vec<u8>,v:u16){out.extend_from_slice(&v.to_le_bytes());}
fn u32le(out:&mut Vec<u8>,v:u32){out.extend_from_slice(&v.to_le_bytes());}
fn dib(size:usize,rgba:&[u8])->Vec<u8>{
    let stride=size.div_ceil(32)*4;
    let mut d=Vec::new();
    u32le(&mut d,40);u32le(&mut d,size as u32);u32le(&mut d,(size*2) as u32);
    u16le(&mut d,1);u16le(&mut d,32);u32le(&mut d,0);u32le(&mut d,(size*size*4) as u32);
    for _ in 0..4 {u32le(&mut d,0);}
    for y in (0..size).rev(){for x in 0..size{
        let i=(y*size+x)*4;d.extend_from_slice(&[rgba[i+2],rgba[i+1],rgba[i],rgba[i+3]]);
    }}
    for y in (0..size).rev(){
        let mut mask=vec![0u8;stride];
        for x in 0..size {if rgba[(y*size+x)*4+3]==0 {mask[x/8]|=1<<(7-x%8);}}
        d.extend_from_slice(&mask);
    }
    assert_eq!(d.len(),40+size*size*4+stride*size);
    d
}
fn main(){
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.svg");
    let out=PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    let rgba=render(64);assert_eq!(rgba.len(),64*64*4);
    assert_eq!(rgba[3],0);assert!(rgba.chunks_exact(4).any(|p|p==[113,239,173,255]));
    fs::write(out.join("pgactivity.rgba"),&rgba).expect("write RGBA icon");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref()==Ok("windows") {
        let sizes=[16usize,24,32,48,64,128,256];
        let mut ico=vec![0,0,1,0];u16le(&mut ico,sizes.len() as u16);
        let mut payload=Vec::new();
        let mut offset=6+16*sizes.len();
        for size in sizes {
            let image=dib(size,&render(size));
            let side=if size==256{0}else{size as u8};
            ico.extend_from_slice(&[side,side,0,0]);u16le(&mut ico,1);u16le(&mut ico,32);
            u32le(&mut ico,image.len() as u32);u32le(&mut ico,offset as u32);
            offset+=image.len();payload.extend_from_slice(&image);
        }
        ico.extend_from_slice(&payload);assert_eq!(ico.len(),offset);
        let path=out.join("pgactivity.ico");
        fs::write(&path,&ico).expect("write ICO");
        winresource::WindowsResource::new()
            .set_icon(path.to_str().expect("Unicode resource path"))
            .set("FileDescription","PGActivity-RS — PostgreSQL Monitor")
            .set("ProductName","PGActivity-RS")
            .set("OriginalFilename","pgactivity.exe")
            .compile().expect("embed Windows icon resource");
    }
}

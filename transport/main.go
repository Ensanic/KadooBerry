// SPDX-License-Identifier: GPL-3.0-or-later
// A private, lifetime-bound SOCKS adapter for TUIC v5. The parent owns stdin.
// Accept only connection data, never a user-provided sing-box config.
package main

import (
    "bufio"
    "context"
    "crypto/rand"
    "encoding/hex"
    "encoding/json"
    "fmt"
    "io"
    "net"
    "os"
    "runtime"
    "strings"
    "time"

    box "github.com/sagernet/sing-box"
    "github.com/sagernet/sing-box/include"
    "github.com/sagernet/sing-box/option"
    sj "github.com/sagernet/sing/common/json"
)

type request struct {
    Address, UUID, Password, SNI, Congestion, Relay string
    Port, DoQPort uint16
    Tun bool
    ALPN []string
}

type object = map[string]any

func main() {
    if run() != nil { os.Exit(1) }
}

func run() error {
    if runtime.GOOS == "android" && os.Getenv("SSL_CERT_DIR") == "" {
        const apex = "/apex/com.android.conscrypt/cacerts"
        if info, err := os.Stat(apex); err == nil && info.IsDir() {
            _ = os.Setenv("SSL_CERT_DIR", apex)
        }
    }
    input := bufio.NewReaderSize(os.Stdin, 65536)
    line, err := input.ReadSlice('\n')
    if err != nil { return err }
    var req request
    if err=json.Unmarshal(line,&req); err!=nil { return err }
    if req.DoQPort!=0 {return serveDNS(input,req.DoQPort)}
    if req.Address=="" || req.Port==0 || req.Password=="" || req.UUID=="" {return io.ErrUnexpectedEOF}
    if req.SNI=="" { req.SNI = req.Address }
    if req.Congestion=="" {req.Congestion="cubic"}
    if req.Relay=="" {req.Relay="native"}
    if req.Congestion!="cubic" && req.Congestion!="bbr" && req.Congestion!="new_reno" {return io.ErrUnexpectedEOF}
    if req.Relay!="native" && req.Relay!="quic" {return io.ErrUnexpectedEOF}
    if len(req.ALPN)==0 {req.ALPN=[]string{"h3"}}
    ctx,cancel:=context.WithTimeout(context.Background(),6*time.Second)
    defer cancel()
    ips,err:=net.DefaultResolver.LookupIPAddr(ctx,strings.Trim(req.Address,"[]"))
    if err!=nil || len(ips)==0{return io.ErrUnexpectedEOF}
    remote:=ips[0].IP
    outbound:=object{
        "type":"tuic","tag":"exit","server":remote.String(),"server_port":req.Port,
        "uuid":req.UUID,"password":req.Password,"congestion_control":req.Congestion,
        "udp_relay_mode":req.Relay,"tls":object{"enabled":true,"server_name":req.SNI,"alpn":req.ALPN},
    }
    if req.Tun && runtime.GOOS=="linux" {outbound["routing_mark"]=0x4b42}
    if req.Tun && runtime.GOOS=="windows" {
        // Identify the egress adapter before Xray installs the virtual routes.
        socket,e:=net.DialUDP("udp",nil,&net.UDPAddr{IP:remote,Port:int(req.Port)})
        if e!=nil {return e}
        local:=socket.LocalAddr().(*net.UDPAddr).IP
        socket.Close()
        interfaces,e:=net.Interfaces()
        if e!=nil {return e}
        for _,device:=range interfaces {
            addrs,_:=device.Addrs()
            for _,addr:=range addrs {
                ip,_,_:=net.ParseCIDR(addr.String())
                if ip.Equal(local) {outbound["bind_interface"]=device.Name}
            }
        }
        if outbound["bind_interface"]==nil{return io.ErrUnexpectedEOF}
    }
    secret:=make([]byte,32)
    if _,err=rand.Read(secret);err!=nil{return err}
    password:=hex.EncodeToString(secret)
    listen,err:=net.Listen("tcp4","127.0.0.1:0")
    if err!=nil{return err}
    port:=listen.Addr().(*net.TCPAddr).Port
    listen.Close()
    config,err:=json.Marshal(object{
        "log":object{"disabled":true},
        "inbounds":[]object{{"type":"socks","listen":"127.0.0.1","listen_port":port,
            "users":[]object{{"username":"kb","password":password}}}},
        "outbounds":[]object{outbound},"route":object{"final":"exit"},
    })
    if err!=nil{return err}
    return serve(input,config,port,password)
}

// Only encrypted packets reach the dedicated Xray UDP inbound. The helper
// never opens a connection to a public resolver in this mode.
func serveDNS(input *bufio.Reader,forward uint16) error {
    listen,err:=net.Listen("tcp4","127.0.0.1:0")
    if err!=nil{return err}
    port:=listen.Addr().(*net.TCPAddr).Port
    listen.Close()
    cfg,err:=json.Marshal(object{
        "log":object{"disabled":true},
        "dns":object{"servers":[]object{{"type":"quic","tag":"encrypted",
            "server":"127.0.0.1","server_port":forward,
            "tls":object{"enabled":true,"server_name":"dns.adguard-dns.com","alpn":[]string{"doq"}}}},"final":"encrypted"},
        "inbounds":[]object{{"type":"direct","tag":"questions","listen":"127.0.0.1",
            "listen_port":port,"network":"tcp","override_address":"127.0.0.1","override_port":53}},
        "route":object{"rules":[]object{{"inbound":"questions","action":"hijack-dns"}}},
    })
    if err!=nil{return err}
    return serve(input,cfg,port,"dns")
}

func serve(input *bufio.Reader,config []byte,port int,password string) error {
    root:=include.Context(context.Background())
    options,err:=sj.UnmarshalExtendedContext[option.Options](root,config)
    if err!=nil{return err}
    instance,err:=box.New(box.Options{Context:root,Options:options})
    if err!=nil{return err}
    defer instance.Close()
    if err=instance.Start();err!=nil{return err}
    if _,err=fmt.Fprintln(os.Stdout,port,password);err!=nil{return err}
    _,err=io.Copy(io.Discard,input)
    return err
}

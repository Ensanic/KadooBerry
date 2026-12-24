// SPDX-License-Identifier: GPL-3.0-or-later
package main

import (
	"context"

	box "github.com/sagernet/sing-box"
	"github.com/sagernet/sing-box/adapter/certificate"
	"github.com/sagernet/sing-box/adapter/endpoint"
	"github.com/sagernet/sing-box/adapter/inbound"
	"github.com/sagernet/sing-box/adapter/outbound"
	"github.com/sagernet/sing-box/adapter/service"
	"github.com/sagernet/sing-box/dns"
	"github.com/sagernet/sing-box/dns/transport/local"
	"github.com/sagernet/sing-box/dns/transport/quic"
	"github.com/sagernet/sing-box/protocol/direct"
	"github.com/sagernet/sing-box/protocol/socks"
	"github.com/sagernet/sing-box/protocol/tuic"
)

// registries lists only the protocols this helper configures. The stock
// sing-box/include package links every protocol and triples the binary.
func registries(ctx context.Context) context.Context {
	inbounds := inbound.NewRegistry()
	direct.RegisterInbound(inbounds)
	socks.RegisterInbound(inbounds)
	outbounds := outbound.NewRegistry()
	direct.RegisterOutbound(outbounds)
	tuic.RegisterOutbound(outbounds)
	resolvers := dns.NewTransportRegistry()
	local.RegisterTransport(resolvers)
	quic.RegisterTransport(resolvers)
	return box.Context(ctx, inbounds, outbounds, endpoint.NewRegistry(), resolvers,
		service.NewRegistry(), certificate.NewRegistry())
}

import { describe, expect, it } from "vitest";

import type { NetworkRule } from "@qterm/services/network";
import { deriveNetworkAccess } from "./networkAccess";

const profileHost = "server.example.com";

describe("deriveNetworkAccess", () => {
  it("describes local listeners and server-side targets", () => {
    const rule: NetworkRule = {
      id: "local-1",
      profileId: "profile-1",
      name: "Web",
      type: "local",
      bindHost: "0.0.0.0",
      bindPort: 8080,
      targetHost: "2001:db8::20",
      targetPort: 80,
      exposed: true,
    };

    expect(deriveNetworkAccess(rule, profileHost)).toEqual({
      description: "本地访问下面的本地地址，Qterm 会自动转发到服务器的 [2001:db8::20]:80",
      fields: [{ label: "本地可访问地址", value: "127.0.0.1:8080" }],
      warning: "监听配置为 0.0.0.0；复制时使用本机回环地址，局域网设备仍可能通过本机实际地址访问。",
    });
  });

  it("uses the SSH profile host as a qualified suggestion for wildcard remote listeners", () => {
    const rule: NetworkRule = {
      id: "remote-1",
      profileId: "profile-1",
      name: "Remote app",
      type: "remote",
      bindHost: "::",
      bindPort: 9000,
      targetHost: "localhost",
      targetPort: 3000,
      exposed: true,
    };

    expect(deriveNetworkAccess(rule, "2001:db8::10")).toEqual({
      description: "远程访问下面的远程地址，Qterm 会自动转发到本地的 localhost:3000",
      fields: [{ label: "远程可访问地址", value: "[2001:db8::10]:9000" }],
      warning: "服务器实际可访问性取决于 SSH GatewayPorts、监听网卡和防火墙配置。",
    });
  });

  it("preserves server loopback semantics for remote forwarding", () => {
    const rule: NetworkRule = {
      id: "remote-2",
      profileId: "profile-1",
      name: "Loopback",
      type: "remote",
      bindHost: "127.0.0.1",
      bindPort: 9001,
      targetHost: "127.0.0.1",
      targetPort: 3001,
      exposed: false,
    };

    expect(deriveNetworkAccess(rule, profileHost)).toEqual({
      description: "远程访问下面的远程地址，Qterm 会自动转发到本地的 127.0.0.1:3001",
      fields: [{ label: "远程可访问地址", value: "127.0.0.1:9001" }],
      warning: "该地址仅能从服务器本机访问。",
    });
  });

  it("formats a browser-ready SOCKS5 connection string", () => {
    const rule: NetworkRule = {
      id: "socks-1",
      profileId: "profile-1",
      name: "Proxy",
      type: "socks5",
      bindHost: "::",
      bindPort: 1080,
      exposed: true,
    };

    expect(deriveNetworkAccess(rule, profileHost)).toEqual({
      fields: [{ label: "SOCKS5 连接地址", value: "socks5://[::1]:1080" }],
      warning: "监听配置为 ::；复制时使用本机回环地址，局域网设备仍可能通过本机实际地址访问。",
      socksEndpoint: { host: "::1", port: 1080 },
    });
  });
});

it("identifies service-side endpoints for Web forwarding", () => {
  const local: NetworkRule = {id:"rule",profileId:"profile",name:"web",type:"local",bindHost:"0.0.0.0",bindPort:8080,targetHost:"localhost",targetPort:3000,exposed:true};
  const access=deriveNetworkAccess(local, profileHost, "server");
  expect(access.fields[0]).toEqual({label:"服务主机可访问地址",value:"127.0.0.1:8080"});
  expect(access.description).toContain("从服务主机");
  expect(access.warning).toContain("服务主机实际地址");
  expect(deriveNetworkAccess({...local,type:"remote"},profileHost,"server").description).toContain("转发到服务主机的 localhost:3000");
});

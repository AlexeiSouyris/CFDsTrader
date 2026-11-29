"""Tests de tailnet_forward (#867): python3 -m pytest infra/scripts/test_tailnet_forward.py"""

import tailnet_forward as tf

IFCONFIG = """lo0: flags=8049<UP,LOOPBACK,RUNNING,MULTICAST> mtu 16384
\tinet 127.0.0.1 netmask 0xff000000
en0: flags=8863<UP,BROADCAST,SMART,RUNNING,SIMPLEX,MULTICAST> mtu 1500
\tinet 192.168.1.20 netmask 0xffffff00 broadcast 192.168.1.255
utun0: flags=8051<UP,POINTOPOINT,RUNNING,MULTICAST> mtu 1280
\tinet6 fe80::1%utun0 prefixlen 64 scopeid 0x17
\tinet 100.90.72.110 --> 100.90.72.110 netmask 0xffffffff
"""


def test_finds_the_tailnet_ip():
    assert tf.ip_from_ifconfig(IFCONFIG) == "100.90.72.110"


def test_ignores_lan_and_loopback():
    assert tf.ip_from_ifconfig(IFCONFIG.split("utun0")[0]) is None


def test_100_outside_cgnat_is_not_tailnet():
    # 100.0.0.0/8 fuera de 100.64.0.0/10 es internet pública: nunca se escucha ahí.
    assert not tf.is_tailnet("100.1.2.3")
    assert not tf.is_tailnet("100.128.0.1")
    assert tf.is_tailnet("100.64.0.1")
    assert tf.is_tailnet("100.127.255.254")
    assert not tf.is_tailnet("no es ip")

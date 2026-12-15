obj-m += xt_ASUS_FULLCONE_NAT1.o

KDIR ?= ../linux-4.19
ARCH ?= arm64
ccflags-y += -I$(srctree)/../bcmkernel/include -I$(srctree)/../bcmkernel/include/uapi

all:
	$(MAKE) -C $(KDIR) M=$(CURDIR) ARCH=$(ARCH) KBUILD_MODPOST_WARN=1 modules

modules: all

clean:
	$(MAKE) -C $(KDIR) M=$(CURDIR) ARCH=$(ARCH) clean

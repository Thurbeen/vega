//go:build !windows

package view

import (
	"os"
	"os/signal"
	"syscall"
)

func notifyResize(sig chan os.Signal) { signal.Notify(sig, syscall.SIGWINCH) }

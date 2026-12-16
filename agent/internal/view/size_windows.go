//go:build windows

package view

import "os"

func notifyResize(chan os.Signal) {}

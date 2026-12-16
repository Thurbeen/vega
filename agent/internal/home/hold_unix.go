//go:build !windows

package home

import (
	"os"
	"syscall"
)

func hold(file *os.File) bool {
	return syscall.Flock(int(file.Fd()), syscall.LOCK_EX|syscall.LOCK_NB) == nil
}

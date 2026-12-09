MEMORY
{
  /* The Arduino SAM-BA bootloader occupies the first 8 KiB of flash. */
  FLASH (rx) : ORIGIN = 0x00000000 + 8K, LENGTH = 256K - 8K
  RAM (rwx)  : ORIGIN = 0x20000000, LENGTH = 32K
}

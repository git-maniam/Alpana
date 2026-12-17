locals {
  a      = 1
  bbbbbb = 2
  cc = [
    "x",
  ]
  ddddddddd = 3
  e         = 4
  ffff      = { k = "v" }
  m = {
    k = 1
  }
  n       = 5
  escaped = "$${v} %%{ if x } é \u202E"
  # note
  o = 6

  blk {
    q = 1
  }
  yy = 2
}

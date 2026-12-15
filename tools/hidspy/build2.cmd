@echo off
rem Builds hidspy2 (32-bit hid.dll proxy) into out2\ ; copy out2\* next to a COPY of the vendor app.
call "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars32.bat" >nul
cd /d "%~dp0"
if not exist out2 mkdir out2
cl /nologo /O2 /MT /LD hidspy2.c /Fo:out2\hidspy2.obj /Fe:out2\hid.dll /link /DEF:hidspy2.def
copy /y C:\Windows\SysWOW64\hid.dll out2\hidreal.dll >nul

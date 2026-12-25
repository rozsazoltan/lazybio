# Windows Biometric Framework references

Microsoft Learn documentation for the WinBio calls in [`src/bio/windows.rs`](src/bio/windows.rs).

- [Biometric service API reference](https://learn.microsoft.com/windows/win32/secbiomet/biometric-service-api-reference)
- [Client error codes](https://learn.microsoft.com/windows/win32/secbiomet/client-error-codes)

## Fingerprint management

- [List enrolled fingerprints — WinBioEnumEnrollments](https://learn.microsoft.com/windows/win32/api/winbio/nf-winbio-winbioenumenrollments)
- [Identify a fingerprint — WinBioIdentify](https://learn.microsoft.com/windows/win32/api/winbio/nf-winbio-winbioidentify)
- [Delete a fingerprint — WinBioDeleteTemplate](https://learn.microsoft.com/windows/win32/api/winbio/nf-winbio-winbiodeletetemplate)
- [Cancel a pending operation — WinBioCancel](https://learn.microsoft.com/windows/win32/api/winbio/nf-winbio-winbiocancel)

## Enrollment

1. [Start enrollment — WinBioEnrollBegin](https://learn.microsoft.com/windows/win32/api/winbio/nf-winbio-winbioenrollbegin)
2. [Capture samples — WinBioEnrollCapture](https://learn.microsoft.com/windows/win32/api/winbio/nf-winbio-winbioenrollcapture)
3. [Save the fingerprint — WinBioEnrollCommit](https://learn.microsoft.com/windows/win32/api/winbio/nf-winbio-winbioenrollcommit)

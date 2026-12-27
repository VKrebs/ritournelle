# Proposal

## Why

Fairness only means something within a known group. People need to sign in, belong to a household and trust that others cannot see it or quietly change its rules.

## What Changes

- First-run setup protected by a one-time code, and no open registration
- Sign-in by password, passkey or an existing login system (OIDC)
- Password reset without email, through a one-time link from a manager
- Households with members, some of them managers
- Invitations, members who have no login, and temporary absence
- An account area where members manage their name, colour, sign-in methods and devices, and can delete their account
- An export of all household data
- Language and regional format that follow a member to every device
- End-to-end encryption of everything the household writes

## Capabilities

### New Capabilities
- `authentication`: signing in, resetting access and managing sessions
- `household-encryption`: encrypting content on devices, unlocking new devices and recovering access
- `household-membership`: households, members, profiles, managers, invitations and absence

### Modified Capabilities
- `localization`: language and regional format belong to the member once accounts exist
- `privacy`: joining needs nothing personal, and network addresses are forgotten quickly

## Impact

Adds accounts, sessions, households and members to storage. Household content is stored encrypted from the first day. Every later request is limited to the caller's household.

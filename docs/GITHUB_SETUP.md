# GitHub Setup & Personal Access Token (PAT) Creation

Follow these steps to create a Personal Access Token (PAT) on GitHub and configure it in CodeDroid to easily push and pull your projects.

---

## Step 1: Generate a GitHub Personal Access Token (PAT)

1. Log in to your GitHub account.
2. Click your profile picture in the top-right corner and go to **Settings**.
3. Scroll down on the left sidebar and click **Developer settings**.
4. Click **Personal access tokens** -> **Tokens (classic)**.
5. Select **Generate new token** -> **Generate new token (classic)**.
6. Provide a name (Note) for the token (e.g., `CodeDroid-App`).
7. Select an Expiration date of your choice.
8. **Crucial:** Select the **`repo`** checkbox scope (this grants full write/push access to repositories).
9. Scroll to the bottom and click **Generate token**.
10. Copy the generated token immediately and store it in a safe place (you will not be able to see it again after refreshing or leaving the page).

---

## Step 2: Configure inside CodeDroid App

1. Open the **Source Control / Git Panel** in the sidebar of the CodeDroid App.
2. Click to expand the **GitHub Setup & Config** section.
3. Fill in the following details:
   - **Name:** Your GitHub username.
   - **Email:** Your GitHub account email.
   - **GitHub Token (PAT):** Paste the token you generated in Step 1 (starts with `ghp_...`).
   - **Set globally (--global):** Check this if you want to use this identity/credentials for all your projects on this device.
4. Click the **Save Config** button.

Once configured, CodeDroid will securely store your credentials and you can use the UI buttons (Push, Pull, Sync) or the terminal without being prompted for your username or password.

const express = require('express');
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');

const app = express();
const PORT = process.env.RES_PORT || 5174;
const CACHE_DIR = path.join(__dirname, 'cache');
const MANIFEST_PATH = path.join(__dirname, 'manifest.json');

// Serve static files
app.use(express.static('public'));
app.use('/api/manifest', express.static(MANIFEST_PATH));

// Resource manifest
app.get('/api/manifest', (req, res) => {
  const manifest = JSON.parse(fs.readFileSync(MANIFEST_PATH, 'utf8'));
  res.json(manifest);
});

// Fetch and cache resource - FIXED: use route params instead of query
app.get('/api/resource/:type/:id', async (req, res) => {
  const { type, id } = req.params;  // FIXED: use req.params
  const resourcePath = path.join(CACHE_DIR, type, id);

  try {
    // Check if cached
    if (fs.existsSync(resourcePath)) {
      const stats = fs.statSync(resourcePath);
      res.set('Cache-Control', 'public, max-age=31536000');
      res.sendFile(resourcePath);
      return;
    }

    // Fetch from GitHub raw URL
    const manifest = JSON.parse(fs.readFileSync(MANIFEST_PATH, 'utf8'));
    const resource = manifest.resources.find(r => r.id === id && r.type === type);
    if (!resource) return res.status(404).send('Resource not found');

    // Download and validate
    const response = await fetch(resource.url);
    const buffer = Buffer.from(await response.arrayBuffer());
    const hash = crypto.createHash('sha256').update(buffer).digest('hex');

    if (hash !== resource.expectedHash) {
      console.error(`Hash mismatch for ${type}/${id}: expected ${resource.expectedHash}, got ${hash}`);
      return res.status(400).send('Resource integrity check failed');
    }

    // Cache the file
    fs.mkdirSync(path.dirname(resourcePath), { recursive: true });
    fs.writeFileSync(resourcePath, buffer);
    res.send(buffer);
  } catch (error) {
    console.error('Resource fetch error:', error);
    res.status(500).send('Failed to fetch resource');
  }
});

// Health check
app.get('/health', (req, res) => {
  res.json({ status: 'ok', timestamp: new Date().toISOString() });
});

app.listen(PORT, () => {
  console.log(`Resource server running on port ${PORT}`);
});
